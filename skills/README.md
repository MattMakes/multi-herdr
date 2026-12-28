# Integrated worker skills

These bundles are maintained copies in this repository. Each folder contains a self-contained Agent Skills entrypoint with a name, a targeted discovery description, and the complete workflow. Only the selected phase's fleet-owned catalog is materialized; harnesses may also discover ambient skills. Workers load relevant bodies on demand. None requires runtime downloads, another skill, an external script, a particular model, or a particular harness tool API.

A bundle is one of these kinds:

- **verbatim**: an unchanged copy of a skill directory, minus dotfiles. Its `copied.json` entry has `"verbatim": true`. No other kind has it.
- **renamed**: a copy with the `godot-` prefix on the name and on every cross-reference. It is not verbatim.
- **adapted**: a curated copy with a set of edits, plus the fleet rules: no subagents, no human approval gate (a message to the orchestrator instead), no machine paths and no `${CLAUDE_*}` variables.
- **combined**: a copied base skill plus references written in this repository.
- **combined and rewritten**: files from several skills merged and rewritten into one skill.
- **own text**: written in this repository.

## Deliberate adaptations

- Preserve research evidence, behavioral preservation, dependency/wiring checks, verified implementation, regression testing, and evidence-based review.
- Replace repeated human approval gates and UI questions with focused orchestrator messages. Existing task authorization remains authoritative; only actions dependent on an unanswered decision are blocked.
- Remove mandatory nested agent fan-out, provider-specific commands, machine paths, bundled-script assumptions, repetitive persuasion, and fixed response rituals. Workers use the tools actually available in their harness.
- `code-analysis` uses project-native analyzers. It bundles no JavaScript engine, metric implementation, config generator, plugins, or dependency installation. Available measurements are reported honestly; an unavailable analyzer gets an explicitly qualitative review, not fabricated scores.
- `security-review` is a direct audit workflow with trust-boundary mapping, deduplication, false-positive verification, and evidence reports. It ships no scanner scripts, language catalogs, report assembler, or hierarchical agent pipeline.
- `orchestrate` is own text, reconciled from the retired external `herdr-orchestrator` and `herdr-worker` skills against the real `horch` CLI: every command, flag and lifecycle claim in those two files was checked against `horch --help` and either carried, corrected or dropped. It is attached to `orchestrator` and `orchestrator-codex` by name and belongs to no phase.
- `make-videos` is own text, from the operator's brief for devblog videos of a game. It plans a series from the git history (milestones, a plan table, scripts and packaging under `devblog/`), holds 2 operator gates, and sends each approved cut through [`orchestrate/references/video-pipeline.md`](orchestrate/references/video-pipeline.md). It also updates a series that exists. It is attached to `orchestrator` and `orchestrator-codex` by name and belongs to no phase.
- `skill-creator` is a verbatim copy of a whole skill directory. It is attached to the Claude `orchestrator` by name and belongs to no phase. `horch teammates --check` fails any other teammate that names it, and every Claude pane switches off the official plugin and the claude.ai-synced copy. The skill tells its user to spawn subagents and to run `claude -p`; the orchestrator's persona tells it to take the skill's no-subagent path instead.
- 13 Godot skills are adapted copies of the `godot-incremental` plugin of `MattMakes/skill-marketplace`: `godot-balance-model-data`, `godot-bot-balance-loop`, `godot-feature-seams-and-saves`, `godot-fleet-game-dev`, `godot-game-audio`, `godot-headless-runs`, `godot-perf-measure`, `godot-pixel-art-pipeline`, `godot-release-and-store`, `godot-safe-refactor`, `godot-test-loop`, `godot-upgrade-tree-design` and `godot-visual-verification`. The adaptations: each name has the `godot-` prefix; each plugin script is a code block on a `references/script-*.md` page; each `SKILL.md` moves detail into `references/*.md` to stay within the 12 KB budget.
- `complexity-sweep` is own text. It gives the code shape that clears each metric, with synthetic examples, and the moves that are forbidden. `teammates/_base/fleet-worker.md` names it.
- `tdd` retains red/green/refactor for meaningful behavior changes and removes unrelated skill-authoring machinery and destructive instructions to delete existing work. Structural checks are appropriate for low-impact prose/config changes.

## Copied files

[copied.json](copied.json) has one entry per bundled skill: `{"name", "copied_files", "verbatim"}` and, when needed, `"budget_exempt"`, sorted by name. `copied_files` lists the files, relative to the skill directory, that were copied into this repository; an own-text skill has `"copied_files": []`. The Godot checks (`scripts/godot/*_check.py --strict-own skills/copied.json`) report a problem in a copied file but do not fail on it; a problem in any other file fails. `"verbatim": true` marks an unchanged copy: `copied_files` lists every file in the directory, and nobody edited them. A test fails a verbatim skill that holds a file outside `copied_files`. A verbatim skill is exempt from the bundled size budget. A renamed, adapted or combined skill over the budget is not verbatim: its entry gives the reason in `"budget_exempt": "<reason>"` instead. Set `budget_exempt` only on a skill over the budget; a test fails a stale one. Every bundled skill needs an entry. A new skill keeps `SKILL.md` at or under 12 KB and its whole directory at or under 160 KB, in `.md` and `.txt` files only; every verbatim skill and every skill with a `budget_exempt` reason is exempt from the size budget, and only `skill-creator`, the 27 copied [Blender skills that ship scripts](#blender-skills), the own-text `blender-3d-print` (2 Python scripts), the 8 [`video-*` skills that ship scripts](#video-skills), the own-text `one-page-design` (its page checker, the checker tests and an HTML starter page) [`skill-intake`](#skill-intake) (its `intake` tool), the own-text [`app-recreate`](#app-recreate) (its `recreate` launcher and JSON schemas), and the 2 [sound skills](#sound-skills): `hark` (its engine package and launcher) and `sound-sourcing` (its workflow scripts and JSON templates), and the combined [`ddd-orchestrate`](#ddd-skills) (its `ddd` CLI, schemas and vendored `elkjs`) are exempt from the text-only rule, plus the 2 GDScript templates in `godot-debug-levers/references/` and 2 files: `godot-build-verify/scripts/godot-run.sh`, the wrapper for every Godot call, and `ui-prop-tester/scripts/ui-prop-tester`, the launcher of the [UI property testing skill](#ui-property-testing-skill) (SKL-11 keeps their execute bits). No skill directory holds a licence or notice file, except the 1 vendored `elkjs` licence at `ddd-orchestrate/scripts/vendor/elkjs/LICENSE`. `horch skills show <id>` prints the copied files. The build never bundles a file or directory whose name starts with `.`.

To refresh a copied skill:

1. Replace the copied files with the new copy, minus dotfiles, and re-apply the edits for an adapted skill.
2. Update the skill's `copied_files` in `copied.json` when the file list changes. Add or drop its `budget_exempt` reason when the copy crosses the size budget.
3. Re-run the gate: `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`.

A file outside `copied_files` is own text, and the gate checks it for parts that nothing uses. Another file of the skill must name each own file under `references/`, or name its folder (`skills_own_reference_files_are_named_in_their_skill` in `crates/horch-core/tests/skills_catalog.rs`). `scripts/deadcode/dead_lint.py check` fails on a function, class or constant of an own script that nothing names. A script test belongs to a suite that `scripts/script-tests.sh` lists, and a test run writes no file into a skill folder: the build bundles every file there.

## Process skills

| Skill | Kind |
| --- | --- |
| [brainstorm](brainstorm/SKILL.md) | adapted |
| [change-impact-map](change-impact-map/SKILL.md) | own text |
| [characterization-tests](characterization-tests/SKILL.md) | own text |
| [check](check/SKILL.md) | adapted |
| [code-analysis](code-analysis/SKILL.md) | adapted |
| [code-review](code-review/SKILL.md) | adapted |
| [code-standard](code-standard/SKILL.md) | own text |
| [complexity-sweep](complexity-sweep/SKILL.md) | own text |
| [create-plan](create-plan/SKILL.md) | adapted |
| [debug](debug/SKILL.md) | adapted |
| [document](document/SKILL.md) | adapted |
| [execute](execute/SKILL.md) | adapted |
| [grill](grill/SKILL.md) | own text |
| [handoff](handoff/SKILL.md) | adapted |
| [humanize-code](humanize-code/SKILL.md) | combined: own text, plus 3 references copied from `improve-code-quality` and `improve-codebase-architecture` |
| [make-videos](make-videos/SKILL.md) | own text |
| [orchestrate](orchestrate/SKILL.md) | own text |
| [pre-flight](pre-flight/SKILL.md) | adapted |
| [research-codebase](research-codebase/SKILL.md) | adapted |
| [retro](retro/SKILL.md) | own text |
| [safe-swap](safe-swap/SKILL.md) | own text |
| [seams-and-dependency-breaking](seams-and-dependency-breaking/SKILL.md) | own text |
| [security-review](security-review/SKILL.md) | adapted |
| [ship-run](ship-run/SKILL.md) | own text |
| [skill-creator](skill-creator/SKILL.md) | verbatim |
| [tdd](tdd/SKILL.md) | adapted |
| [trace](trace/SKILL.md) | adapted |
| [wf-release-readiness](wf-release-readiness/SKILL.md) | own text |
| [wf-research](wf-research/SKILL.md) | own text |
| [wf-trust-the-tests](wf-trust-the-tests/SKILL.md) | own text |

## Design skills

| Skill | Kind |
| --- | --- |
| [addictive-game-design-review](addictive-game-design-review/SKILL.md) | own text |
| [art-direction](art-direction/SKILL.md) | combined and rewritten |
| [brand-identity](brand-identity/SKILL.md) | combined and rewritten |
| [design-imagery](design-imagery/SKILL.md) | combined and rewritten |
| [design-system](design-system/SKILL.md) | combined and rewritten |
| [game-highlight-reel](game-highlight-reel/SKILL.md) | own text |
| [game-juice](game-juice/SKILL.md) | own text |
| [game-overhaul-brief](game-overhaul-brief/SKILL.md) | own text |
| [incremental-game-design](incremental-game-design/SKILL.md) | own text |
| [landing-page](landing-page/SKILL.md) | combined and rewritten |
| [motion-gsap](motion-gsap/SKILL.md) | combined and rewritten |
| [one-page-design](one-page-design/SKILL.md) | own text |
| [ui-redesign](ui-redesign/SKILL.md) | combined and rewritten |
| [ui-taste](ui-taste/SKILL.md) | combined and rewritten |

`design-system` bundles its palette generator. Run its repository tests with `python3 -m unittest discover -s tests/skills/design-system -p 'test_*.py'`.

## Swift and Apple skills

These skills attach by name to the Swift teammates and belong to no phase. The App Store skills never change App Store Connect: each live write becomes a dry-run sent to the orchestrator.

| Skill | Kind |
| --- | --- |
| [app-intents](app-intents/SKILL.md) | verbatim |
| [app-store-changelog](app-store-changelog/SKILL.md) | adapted |
| [appkit-accessibility-auditor](appkit-accessibility-auditor/SKILL.md) | adapted, path fix only |
| [appstore-review](appstore-review/SKILL.md) | adapted |
| [asc-cli-usage](asc-cli-usage/SKILL.md) | adapted |
| [asc-crash-triage](asc-crash-triage/SKILL.md) | verbatim |
| [asc-id-resolver](asc-id-resolver/SKILL.md) | verbatim |
| [asc-metadata-sync](asc-metadata-sync/SKILL.md) | adapted, dry-run only |
| [asc-submission-health](asc-submission-health/SKILL.md) | adapted, diagnosis only |
| [asc-xcode-build](asc-xcode-build/SKILL.md) | adapted |
| [background-execution](background-execution/SKILL.md) | verbatim |
| [ios-simulator-run](ios-simulator-run/SKILL.md) | adapted, rewritten as a playbook |
| [observability](observability/SKILL.md) | verbatim |
| [swift-code-audit](swift-code-audit/SKILL.md) | adapted |
| [swift-concurrency-pro](swift-concurrency-pro/SKILL.md) | adapted |
| [swift-focusengine-pro](swift-focusengine-pro/SKILL.md) | verbatim |
| [swift-format-style](swift-format-style/SKILL.md) | adapted |
| [swift-security-expert](swift-security-expert/SKILL.md) | adapted SKILL.md, verbatim references |
| [swift-testing-pro](swift-testing-pro/SKILL.md) | adapted |
| [swiftdata-pro](swiftdata-pro/SKILL.md) | adapted |
| [swiftdata-testing](swiftdata-testing/SKILL.md) | adapted |
| [swiftui-accessibility-auditor](swiftui-accessibility-auditor/SKILL.md) | adapted, path fix only |
| [swiftui-liquid-glass](swiftui-liquid-glass/SKILL.md) | adapted |
| [swiftui-performance-audit](swiftui-performance-audit/SKILL.md) | adapted |
| [swiftui-pro](swiftui-pro/SKILL.md) | adapted |
| [uikit-accessibility-auditor](uikit-accessibility-auditor/SKILL.md) | adapted, path fix only |
| [widgets](widgets/SKILL.md) | verbatim |
| [writing-for-interfaces](writing-for-interfaces/SKILL.md) | adapted SKILL.md, verbatim references |

## Pixel art VFX skill

`pixel-vfx` and `pixel-vfx-library` belong to no phase; they attach by name to `pixel-vfx-artist`. It teaches effects as code (a colour buffer with ordered dither and an additive light buffer), a draft, render, look and refine loop, a quality bar, game-feel timing data for hit-stop, and sprite-sheet export for any engine. Its tool, `pxfx.mjs`, is a code block on `references/script-pxfx.md`: Node 18 or later, standard library only. It renders contact sheets, writes sprite sheets with Aseprite-style JSON, checks effects and starts new ones.

It is own text, written clean-room. One person read [patch-gg/pixelfx](https://github.com/patch-gg/pixelfx) (MIT, commit `a841596`) and wrote a behaviour spec in their own words. A second writer, who never saw that project, wrote the skill and the tool from the spec alone. No text or code was copied, so the skill needs no notice file and no runtime download.

`pixel-vfx-library` holds original example effects in 21 categories (fire, explosions, water, ice, lightning, sci-fi, melee, impacts, projectiles, spawn, arcane, holy, shadow, status, nature, weather, UI, pickups, transitions, critters and moves), one Markdown page per category. The tool's `lib list` and `lib get` commands search them and copy one into a project. They were written clean-room from one-line briefs.

The specs the clean writers worked from are in [docs/cleanroom/pixel-vfx/](../docs/cleanroom/pixel-vfx/).

| Skill | Kind |
| --- | --- |
| [pixel-vfx](pixel-vfx/SKILL.md) | own text (clean-room) |
| [pixel-vfx-library](pixel-vfx-library/SKILL.md) | own text (clean-room) |

## Engineering and product skills

These skills belong to no phase; each attaches by name to the specialist whose work it covers. 8 are own text: `ci-triage` is for `qa-engineer` and `opus-hardening` (it sorts a red CI run into a class, reproduces it with the exact CI command and fixes the cause, with no quarantine of a flaky test), `product-requirements` is for `product-lead`, `system-design` for `staff-engineer`, `architecture-review` for `architect-reviewer`, `creative-council` is for the 3 council seats, `api-contracts` and `data-migrations` are for `backend-developer` (`staff-engineer` names both under `available_skills`), and `patch-around-audit` is for `root-cause-auditor`: it finds code that was patched around a stale comment, test or core flaw (guards, special cases, flags and wrappers beside an anchor that nobody changed), writes a report with the evidence and the decisions it needs, and fixes a site at its root when the task says so. 2 are adapted: `codebase-design` is the shared vocabulary for module design (deep modules, interfaces, seams) and is carried by `architect-reviewer`, `staff-engineer` and `opus-architect`; `backend-developer`, `frontend-developer`, `opus-domain`, `opus`, `codex-sol` and `codex-reviewer` name it under `available_skills`. `improve-codebase-architecture` is a review procedure that finds deepening candidates and writes an HTML report. `opus-architect` carries it because it has Write and no Edit: it writes the report and edits no code. `staff-engineer` names it under `available_skills`. `architect-reviewer` does not carry it, because that seat is read-only on purpose. The own-text skills are language- and framework-neutral: each tells the worker to follow the repository's own tools and to check library behaviour with a docs tool.

| Skill | Kind |
| --- | --- |
| [api-contracts](api-contracts/SKILL.md) | own text |
| [architecture-review](architecture-review/SKILL.md) | own text |
| [ci-triage](ci-triage/SKILL.md) | own text |
| [codebase-design](codebase-design/SKILL.md) | adapted |
| [creative-council](creative-council/SKILL.md) | own text |
| [data-migrations](data-migrations/SKILL.md) | own text |
| [improve-codebase-architecture](improve-codebase-architecture/SKILL.md) | adapted |
| [patch-around-audit](patch-around-audit/SKILL.md) | own text |
| [product-requirements](product-requirements/SKILL.md) | own text |
| [system-design](system-design/SKILL.md) | own text |

## Mutation testing skills

These skills are own text and belong to no phase. `mutation-test-engineer` names them. `mutation-testing` covers a test together with its proof: the claim and where its expected value comes from, the mutation, the kill by assertion, and the record; its references hold the mutations to write by hand for each kind of boundary, the triage of a surviving mutant, and the research behind the rules with sources. `test-oracle-audit` covers tests that exist: the 12 kinds of test that cannot fail, the delete-the-body check, and telling a crash from an assertion kill. `cargo-mutants` covers the Rust tool, checked against version 27.1: what it generates, what it cannot, scoping a run, reading the results, and the config file. `mutation-test-engineer` gets it only in a project with a `Cargo.toml`.

| Skill | Kind |
| --- | --- |
| [cargo-mutants](cargo-mutants/SKILL.md) | own text |
| [mutation-testing](mutation-testing/SKILL.md) | own text |
| [test-oracle-audit](test-oracle-audit/SKILL.md) | own text |

## Schema design skills

These 3 skills are own text. They belong to no phase. `database-dojo` carries all 3. The seats that design, plan or research software and games name them under `available_skills`. Each interviews the engineer about the requirements, checks that its database type fits, gives the options for each choice with the benefit and the cost, and writes a data model record that works at today's scale and is easy to extend and to contract later. `schema-design-relational` covers relational databases, `schema-design-nosql` covers document, key-value and wide-column stores and event logs, and `schema-design-graph` covers labeled property graphs and RDF stores. Each lists its sources in `references/sources.md`.

| Skill | Kind |
| --- | --- |
| [schema-design-graph](schema-design-graph/SKILL.md) | own text |
| [schema-design-nosql](schema-design-nosql/SKILL.md) | own text |
| [schema-design-relational](schema-design-relational/SKILL.md) | own text |

## DDD skills

`ddd-orchestrate` belongs to no phase. The orchestrator loads it for a DDD run: 10 steps over 1 `ddd/` workspace, 2 operator gates, and a context fan-out for steps 08 to 10. It is combined: own-text `SKILL.md` plus the `ddd` CLI, schemas, references and vendored `elkjs` adapted from `MattMakes/skill-marketplace` (`plugins/software`, commit `17be4c648d4d`), renumbered for the `balance` step at 07. All runtime JavaScript lives in its `scripts/`, so workers run it with `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`. Its tests are in `tests/skills/ddd/` and run in the gate. The step skills `ddd-understand`, `ddd-discover`, `ddd-decompose`, `ddd-strategize`, `ddd-connect` and `ddd-organise` (steps 01 to 06) and `ddd-define`, `ddd-code` and `ddd-contracts` (steps 08 to 10) are adapted text-only copies from the same commit: they run the `ddd` CLI of `ddd-orchestrate`, read its references with `horch skills read`, and never ask the operator. Steps 08 to 10 also run in `context` mode (1 bounded context, checked by `ddd <step> check-context`) and in `merge` mode (`ddd <step> merge`). `ddd-balance` (step 07, Run 1 after `organise` and the Run 2 final pass after step 10) is own text: it summarises the balanced-coupling model of https://coupling.dev in this repository's words and copies no text from other repositories.

| Skill | Kind |
| --- | --- |
| [ddd-balance](ddd-balance/SKILL.md) | own text |
| [ddd-code](ddd-code/SKILL.md) | adapted |
| [ddd-connect](ddd-connect/SKILL.md) | adapted |
| [ddd-contracts](ddd-contracts/SKILL.md) | adapted |
| [ddd-decompose](ddd-decompose/SKILL.md) | adapted |
| [ddd-define](ddd-define/SKILL.md) | adapted |
| [ddd-discover](ddd-discover/SKILL.md) | adapted |
| [ddd-orchestrate](ddd-orchestrate/SKILL.md) | combined |
| [ddd-organise](ddd-organise/SKILL.md) | adapted |
| [ddd-strategize](ddd-strategize/SKILL.md) | adapted |
| [ddd-understand](ddd-understand/SKILL.md) | adapted |

## Rust skills

These skills are own text. They belong to no phase; the Rust seats name them, as `docs/specs/godot-rust-support.md` sets out. `rust-unsafe-review` covers `// SAFETY:` contracts, pointer provenance and aliasing, FFI and GDExtension boundaries, and Miri. `rust-async` covers ownership across `.await`, cancellation in `select!`, `Send` bounds, blocking calls and bounded channels. `rust-cargo-workspace` covers `[workspace.dependencies]`, additive features, MSRV, the lockfile and the workspace clippy gate. `rust-error-handling` covers typed library errors, contextual application errors, the cause chain and no panics on untrusted input. `rust-perf` covers measuring first with `cargo bench` and Criterion baselines, allocation profiling, borrowing instead of cloning, iterator versus index trade-offs and no `unsafe` without a benchmark. `rust-fuzz` covers property tests with a fixed-seed PRNG or `proptest`, `cargo fuzz` harnesses, and shrinking each failure into a named regression test. `rust-testing` covers unit, integration and doc tests, hermetic temp-dir fixtures, `cargo test --workspace --no-fail-fast` and `cargo nextest`, and asserting error variants. Each tells the worker to follow the repository's own crates and to check library behaviour with a docs tool.

| Skill | Kind |
| --- | --- |
| [rust-async](rust-async/SKILL.md) | own text |
| [rust-cargo-workspace](rust-cargo-workspace/SKILL.md) | own text |
| [rust-error-handling](rust-error-handling/SKILL.md) | own text |
| [rust-fuzz](rust-fuzz/SKILL.md) | own text |
| [rust-perf](rust-perf/SKILL.md) | own text |
| [rust-testing](rust-testing/SKILL.md) | own text |
| [rust-unsafe-review](rust-unsafe-review/SKILL.md) | own text |

## UI property testing skill

`ui-prop-tester` is own text, written clean-room from the behaviour spec in [docs/specs/ui-prop-tester.md](../docs/specs/ui-prop-tester.md). It teaches the `ui-prop-tester` tool (the `crates/ui-prop-tester` workspace crate): seeded random walks over a web page in Chromium or a program in a pseudo-terminal, with temporal properties checked after every step, and trace reading, replay and shrinking for each failure. It belongs to no phase; `qa-engineer` and `frontend-developer` name it under `available_skills`. It ships 3 things: `SKILL.md`, 4 reference pages (specifications, browser, terminal, traces) and the launcher `scripts/ui-prop-tester`. The launcher runs `UI_PROP_TESTER_BIN`, then `ui-prop-tester` on `PATH`, then a cached build under `~/.local/state/horch/ui-prop-tester/bin/` that it builds from a multi-herdr checkout on first use; with no binary and no checkout it exits 3 and prints the `cargo install` command. The tool is not part of a horch release archive.

| Skill | Kind |
| --- | --- |
| [ui-prop-tester](ui-prop-tester/SKILL.md) | own text |

## Web platform skill

`web-platform-guides` is own text. It gives short guides on native HTML, CSS and browser APIs in `references/`, 1 file for each category, with an index; a worker finds a guide with the index or `rg`, with no tool and no network. It belongs to no phase; `frontend-developer`, `landing-page-builder`, `motion-engineer` and `design-critic` name it under `skills`.

| Skill | Kind |
| --- | --- |
| [web-platform-guides](web-platform-guides/SKILL.md) | own text |

## Unreal Engine skills

These skills belong to no phase; an Unreal Engine teammate attaches them by name. `ue-project-context` is adapted: its interview becomes `[unknown]` markers and one `QUESTION:` to the orchestrator. The 3 own-text skills are written in this repository. `blender-ue-pipeline` is for the Blender teammate that hands assets to the Unreal teammates; it is checked against the Blender 5.2 API and the Unreal Engine 5.8 FBX pipeline docs. `blender-modeling`, `blender-rigging` and `blender-baking` are own text for the same teammate: they cover building the asset that `blender-ue-pipeline` exports, and every helper function in their references was run against the `bpy` 5.0.1 module.

| Skill | Kind |
| --- | --- |
| [blender-baking](blender-baking/SKILL.md) | own text |
| [blender-modeling](blender-modeling/SKILL.md) | own text |
| [blender-rigging](blender-rigging/SKILL.md) | own text |
| [blender-ue-pipeline](blender-ue-pipeline/SKILL.md) | own text |
| [ue-actor-component-architecture](ue-actor-component-architecture/SKILL.md) | verbatim |
| [ue-ai-navigation](ue-ai-navigation/SKILL.md) | verbatim |
| [ue-animation-system](ue-animation-system/SKILL.md) | verbatim |
| [ue-async-threading](ue-async-threading/SKILL.md) | verbatim |
| [ue-audio-system](ue-audio-system/SKILL.md) | verbatim |
| [ue-blueprint-cpp-interop](ue-blueprint-cpp-interop/SKILL.md) | verbatim |
| [ue-build-verify](ue-build-verify/SKILL.md) | own text |
| [ue-character-movement](ue-character-movement/SKILL.md) | verbatim |
| [ue-cpp-foundations](ue-cpp-foundations/SKILL.md) | verbatim |
| [ue-data-assets-tables](ue-data-assets-tables/SKILL.md) | verbatim |
| [ue-editor-scripting](ue-editor-scripting/SKILL.md) | own text |
| [ue-editor-tools](ue-editor-tools/SKILL.md) | verbatim |
| [ue-game-features](ue-game-features/SKILL.md) | verbatim |
| [ue-gameplay-abilities](ue-gameplay-abilities/SKILL.md) | verbatim |
| [ue-gameplay-cameras](ue-gameplay-cameras/SKILL.md) | verbatim |
| [ue-gameplay-framework](ue-gameplay-framework/SKILL.md) | verbatim |
| [ue-gameplay-tags-messaging](ue-gameplay-tags-messaging/SKILL.md) | verbatim |
| [ue-input-system](ue-input-system/SKILL.md) | verbatim |
| [ue-mass-entity](ue-mass-entity/SKILL.md) | verbatim |
| [ue-materials-rendering](ue-materials-rendering/SKILL.md) | verbatim |
| [ue-module-build-system](ue-module-build-system/SKILL.md) | verbatim |
| [ue-mover](ue-mover/SKILL.md) | verbatim |
| [ue-networking-replication](ue-networking-replication/SKILL.md) | verbatim |
| [ue-niagara-effects](ue-niagara-effects/SKILL.md) | verbatim |
| [ue-physics-collision](ue-physics-collision/SKILL.md) | verbatim |
| [ue-procedural-generation](ue-procedural-generation/SKILL.md) | verbatim |
| [ue-project-context](ue-project-context/SKILL.md) | adapted |
| [ue-sequencer-cinematics](ue-sequencer-cinematics/SKILL.md) | verbatim |
| [ue-serialization-savegames](ue-serialization-savegames/SKILL.md) | verbatim |
| [ue-state-trees](ue-state-trees/SKILL.md) | verbatim |
| [ue-testing-debugging](ue-testing-debugging/SKILL.md) | verbatim |
| [ue-ui-umg-slate](ue-ui-umg-slate/SKILL.md) | verbatim |
| [ue-world-level-streaming](ue-world-level-streaming/SKILL.md) | verbatim |

## Blender skills

These 29 skills belong to no phase; a teammate attaches them by name. 28 of them are verbatim copies of a whole skill directory, so each copy's `references/`, `scripts/` and `assets/` files are unchanged. 26 of them ship Python helper scripts in `scripts/`. `blender-addon-development` ships an add-on template in `assets/addon_template/`: 3 `.py` files and 1 `.toml` manifest. These 27 copied skills are exempt from the text-only rule. `blender-workflow-recipes` holds `SKILL.md` only. The 4 own-text `blender-*` skills in the Unreal Engine table above are separate. `blender-3d-print` is own text: it makes a mesh printable on an FDM or resin printer, and its 2 scripts (`print_check.py`, `print_fix.py`) are exempt from the text-only rule. `scripts/live/blender-3d-print.sh` runs them on fixture meshes on the installed Blender.

| Skill | Kind |
| --- | --- |
| [blender-3d-print](blender-3d-print/SKILL.md) | own text |
| [blender-addon-development](blender-addon-development/SKILL.md) | verbatim |
| [blender-animation](blender-animation/SKILL.md) | verbatim |
| [blender-asset-qa](blender-asset-qa/SKILL.md) | verbatim |
| [blender-character-rigging](blender-character-rigging/SKILL.md) | verbatim |
| [blender-clothing](blender-clothing/SKILL.md) | verbatim |
| [blender-core](blender-core/SKILL.md) | verbatim |
| [blender-environment-kits](blender-environment-kits/SKILL.md) | verbatim |
| [blender-export-pipelines](blender-export-pipelines/SKILL.md) | verbatim |
| [blender-facial-shapekeys](blender-facial-shapekeys/SKILL.md) | verbatim |
| [blender-game-optimization](blender-game-optimization/SKILL.md) | verbatim |
| [blender-geometry-nodes](blender-geometry-nodes/SKILL.md) | verbatim |
| [blender-hair-grooming](blender-hair-grooming/SKILL.md) | verbatim |
| [blender-hardsurface-modeling](blender-hardsurface-modeling/SKILL.md) | verbatim |
| [blender-lighting-lookdev](blender-lighting-lookdev/SKILL.md) | verbatim |
| [blender-pbr-materials](blender-pbr-materials/SKILL.md) | verbatim |
| [blender-pipeline-automation](blender-pipeline-automation/SKILL.md) | verbatim |
| [blender-rendering](blender-rendering/SKILL.md) | verbatim |
| [blender-retopology-uv](blender-retopology-uv/SKILL.md) | verbatim |
| [blender-scene-setup](blender-scene-setup/SKILL.md) | verbatim |
| [blender-sculpting](blender-sculpting/SKILL.md) | verbatim |
| [blender-simulation](blender-simulation/SKILL.md) | verbatim |
| [blender-stylized-npr](blender-stylized-npr/SKILL.md) | verbatim |
| [blender-texture-baking](blender-texture-baking/SKILL.md) | verbatim |
| [blender-texturing](blender-texturing/SKILL.md) | verbatim |
| [blender-time-of-day](blender-time-of-day/SKILL.md) | verbatim |
| [blender-video-editing](blender-video-editing/SKILL.md) | verbatim |
| [blender-weather-fx](blender-weather-fx/SKILL.md) | verbatim |
| [blender-workflow-recipes](blender-workflow-recipes/SKILL.md) | verbatim |

## Video skills

These 16 skills are own text and belong to no phase; a `video-*` teammate attaches them by name (see [`teammates/README.md`](../teammates/README.md)). 8 ship runnable scripts that use only the Python standard library, Node built-ins, `ffmpeg` and `ffprobe`: `video-audio`, `video-capture`, `video-motion`, `video-produce`, `video-qa`, `video-motion-match`, `video-render` and `video-storyboard`. A script calls a sibling skill only when the same teammate carries it. The orchestrator's wave recipe is in [`orchestrate/references/video-pipeline.md`](orchestrate/references/video-pipeline.md).

| Skill | Kind |
| --- | --- |
| [video-art-motion](video-art-motion/SKILL.md) | own text |
| [video-audio](video-audio/SKILL.md) | own text |
| [video-capture](video-capture/SKILL.md) | own text |
| [video-character](video-character/SKILL.md) | own text |
| [video-direction](video-direction/SKILL.md) | own text |
| [video-manim](video-manim/SKILL.md) | own text |
| [video-motion](video-motion/SKILL.md) | own text |
| [video-motion-craft](video-motion-craft/SKILL.md) | own text |
| [video-motion-match](video-motion-match/SKILL.md) | own text |
| [video-motion-styles](video-motion-styles/SKILL.md) | own text |
| [video-plates](video-plates/SKILL.md) | own text |
| [video-produce](video-produce/SKILL.md) | own text |
| [video-qa](video-qa/SKILL.md) | own text |
| [video-render](video-render/SKILL.md) | own text |
| [video-storyboard](video-storyboard/SKILL.md) | own text |
| [video-webgl](video-webgl/SKILL.md) | own text |

6 of the 16 are text only and restate techniques that public projects teach: `video-motion-craft`, `video-motion-styles`, `video-art-motion`, `video-plates`, `video-manim` and `video-webgl`. So does the own-text `godot-cutscenes` skill, the page `video-motion-match/references/motion-fidelity.md`, the page `video-audio/references/measured-tools.md` and the page `sound-sourcing/references/openverse.md`. One reader went through each project and wrote a digest of its methods and numbers in its own words; the skills were written from the digests, the tools' public behaviour and this repository's own pipeline rules. No text, code or asset was copied, no skill downloads anything, and each tool is optional: a teammate uses it only when the host already has it.

| Project | Licence | What the skills take from it | Where |
| --- | --- | --- | --- |
| NiazMorshed2007/reanimate | MIT | fidelity levels, the per-property motion table, easing and spring fits from measured frames, the activity curve, pass numbers | `video-motion-match` |
| LottieFiles/motion-design-skill | MIT | motion personalities, durations by size and distance, easing by role, layer and stagger budgets, the principles with amounts | `video-motion-craft`, `godot-cutscenes` |
| Tejashmakwana/motionmaxxing | Apache-2.0 | measured defaults of professional films, the 2-sided transition row, blur grammar, frame clocks, the tells of template motion | `video-motion-craft` |
| Vincentwei1021/mg-styles-15 | MIT | 15 motion-graphics styles as testable features | `video-motion-styles` |
| Leonxlnx/cinetic | MIT | the launch-film form: spine, acts, type and product beats, the carried element, pacing limits | `video-motion-styles` |
| alchaincyf/huashu-art-motion | MIT | the 2-pass stroke renderer, per-style recipes, stable seeded strokes, stepped paint time | `video-art-motion`, `godot-cutscenes` |
| alexgreensh/anidoodle | Apache-2.0 | the pen ribbon, wobble and boil, draw-on order, seamless loops, seams by meaning | `video-art-motion`, `godot-cutscenes` |
| ManimCommunity/manim | MIT | formula and graph animation rendered to frames | `video-manim` |
| EL4CTEO/blender-skills | MIT | the 28 copied `blender-*` skills (already bundled); the film page adds camera rigs and the render order | `video-plates` |
| Alchemist0823/three.quarks | MIT | particle systems, replayed at a fixed step | `video-webgl` |
| pmndrs/react-postprocessing, pmndrs/postprocessing | MIT, Zlib | the effect chain and its order | `video-webgl` |
| cocopon/tweakpane | MIT | sliders for look-development, frozen into `look.json` | `video-webgl` |
| storytold/effectcraft | MIT OR Apache-2.0 | layer composites from its command line (alpha software) | `video-plates` |
| remotion-dev/skills | Remotion licence, not open source | frame-pure composition rules, the caption shape, render commands; the operator answers the licence question first | `video-plates` |
| Openverse API | service; each recording has its own terms | 1 search over many open libraries, then the usual rights audit | `sound-sourcing` |
| librosa/librosa | ISC | beat, onset and energy measurements written to files | `video-audio` |
| m-bain/whisperX | BSD-2-Clause | word times, read by `sync_sheet.py --words-dir` | `video-audio` |
| FFmpeg | LGPL or GPL by build | encode, checks and composites; already required | `video-plates`, `video-render` |

The licences of the first 7 rows, `blender-skills`, `effectcraft` and the Remotion skills were read from each repository on 2026-11-21. The other rows are from general knowledge and were not read in that session. Check a licence on the project's own page before you rely on this table.

## Skill intake

`skill-intake` takes a skill source (a GitHub repo, a local folder or an archive) through a security sweep, a clean-room rewrite, 2 gates and an install, and it belongs to no phase. It is combined: own text plus the `task` and `schema` modules ported from the `clean-room` skill (`copied_files` in `copied.json`). It ships its `intake` tool as standard-library Python in `scripts/`, so it is exempt from the text-only rule. Its tests are in `scripts/skill-intake/tests/` and run in the gate. The skill uses subagents only in a plain session; in a fleet it starts its clean-room roles as fleet workers.

| Skill | Kind |
| --- | --- |
| [skill-intake](skill-intake/SKILL.md) | combined |

## App recreate

`app-recreate` is own text and belongs to no phase. It acquires an outside application (a local folder, a git URL or an archive) into a quarantine, or takes a web origin with no source, inventories its files, dependencies, licences and assets, and builds a capability list for the operator. It ships its `recreate` launcher and JSON schemas, so it is exempt from the text-only rule. Its `copied.json` entry has `budget_exempt`: it ships a JSON schema for each record and the reference text of 7 roles, over the 160 KiB folder budget. The launcher has no library of its own: it loads `intakelib` from the sibling `skill-intake` folder, which must sit beside it in the repository and in a skill bundle. Its state base, `~/.local/state/app-recreate/`, is separate from the `skill-intake` base. Its tests are in `tests/skills/app-recreate/` and run in the gate.

| Skill | Kind |
| --- | --- |
| [app-recreate](app-recreate/SKILL.md) | own text |

## Sound skills

`hark` and `sound-sourcing` are own text, written clean-room ([ADR 0257](../docs/adr/0257-hark-is-a-clean-room-work-and-maintainers-never-open-the-upstream-source.md)). `hark` teaches the hark engine (listen, measure, forge, fit, bank, kit, timeline, critique) for video SFX and game SFX, and ships the engine package under `engine/` and its launcher `scripts/hark`. `sound-sourcing` builds a film soundtrack from real recordings (brief, sourcing, usage-rights audit, music edit, mix, master, QA, variants, credits, mux) and ships its Python scripts, each with a `--self-test`, and JSON templates. Both are exempt from the text-only rule. `audio-review` is own text and is text only: a blind review rubric for SFX and mixes that the `audio-reviewer` teammate on agy reads with `horch skills read`, because agy loads no bundled skills.

| Skill | Kind |
| --- | --- |
| [audio-review](audio-review/SKILL.md) | own text |
| [hark](hark/SKILL.md) | own text |
| [sound-sourcing](sound-sourcing/SKILL.md) | own text |

## Godot skills

Skills for the 20 `godot-*` teammates (see [`teammates/README.md`](../teammates/README.md)). They belong to no phase; a Godot teammate attaches them by name. The 84 skills are of 4 kinds, named in the Kind column: 31 **renamed** or **adapted** skills; 36 **combined** skills, each a renamed skill with an extended description plus own-text `references/*.md`; and **own text**, which is 17 skills written in this repository (genres, gameplay loops, combat, economy, quests, dimension ports, version migration, cutscenes, `godot-project-context`, `godot-build-verify`, `godot-scene-files`, `godot-language-choice`, `godot-sound-design`, `godot-save-security`, `godot-library`, `godot-hfr-hunt`, `godot-debug-levers`). `godot-hfr-hunt` is a 5-step workflow that finds what keeps a game from 200 to 300 fps, written from the 5 reports in `ai_docs/reports/godot-hfr/`; its GDScript recorder ran in a macOS release export of Godot 4.7.2. `godot-library` is a reference library, not a procedure: its `SKILL.md` is an index and each of its 35 `references/*.md` shelves holds the advanced and less-common techniques of one area, written from the stable manual, the class reference and the engine team's release notes and articles. Every Godot teammate expects it and names the shelves for its role in the 2nd paragraph of its briefing. Own-text references and code blocks are written in this repository's own words. `godot-grill` and `godot-brainstorming` are adapted: they ask the orchestrator one `QUESTION:` instead of asking a human. The 5 addon skills name their pinned addon version in the text. The skills target Godot 4.7 only (4.7.2 is the latest stable release): `scripts/godot/api_check.py` checks the engine calls in a skill against a `--doctool` dump of 4.7.2, and `scripts/godot/gdscript_blocks_check.py` parses its GDScript blocks on 4.7.2. Each command in the other own-text skills was run on Godot 4.7.2, except `godot-cutscenes`: the session that wrote it had no engine, so every block in it carries `proof: not run (needs Godot)` and gets its first parse in the gate on a host with Godot; the library's code blocks were checked against the 4.7.2 class reference and get their first engine parse in the gate. Failures in copied text do not fail these checks; they ratchet against `scripts/godot/copied-baseline.json` (a count can only go down). `scripts/godot/gameplay_scenarios.py` runs the gameplay, combat, economy and quest bundles headless in the gate.

**Proof levels.** A note `proof: <level>` next to a claim says how far this repository proved it on Godot 4.7.2:

- `proof: headless-run`: a headless Godot run executed the code and checked the result.
- `proof: parse-checked only`: the code parses (GDScript) or compiles (C#, with `dotnet` and `Godot.NET.Sdk`), and nothing ran it. Every GDScript or C# block without a note is at this level. On 2026-10-07 Godot .NET 4.7.2 ran a C# scene and a C# signal headless (`docs/live-checks/godot-csharp.md`); a C# block without a note stays compile-checked only. Copied and renamed skills with verbatim text (for example `godot-csharp-godot` and `godot-csharp-signals`) carry no per-claim notes, and their C# examples are parse-checked only. On a host with Godot .NET 4.7, the live check `scripts/godot/live_csharp.sh` runs a C# scene and a C# signal headless.
- `proof: not run (needs <hardware>)`: nothing here ran it, because it needs something a headless run on the test host does not have: a GPU renderer (shaders, GPU particles, MSAA), an XR headset, a store SDK or console kit, a router (UPnP), certificates or a service (TLS, a matchmaker), a release export template, Linux, or a human play test (game feel). No shader block is compiled: headless Godot compiles no shader.

The notes are in own text. A copied file keeps its upstream text and has a note only where the fleet already edited it; another claim in a copied file has no note and stays at the level its source gives it.

| Skill | Kind |
| --- | --- |
| [godot-2d-essentials](godot-2d-essentials/SKILL.md) | combined |
| [godot-3d-essentials](godot-3d-essentials/SKILL.md) | combined |
| [godot-ability-system](godot-ability-system/SKILL.md) | combined |
| [godot-addon-development](godot-addon-development/SKILL.md) | renamed |
| [godot-ai-navigation](godot-ai-navigation/SKILL.md) | combined |
| [godot-animation-system](godot-animation-system/SKILL.md) | combined |
| [godot-assets-pipeline](godot-assets-pipeline/SKILL.md) | renamed |
| [godot-audio-system](godot-audio-system/SKILL.md) | combined |
| [godot-balance-model-data](godot-balance-model-data/SKILL.md) | adapted |
| [godot-beehave](godot-beehave/SKILL.md) | renamed |
| [godot-bot-balance-loop](godot-bot-balance-loop/SKILL.md) | adapted |
| [godot-brainstorming](godot-brainstorming/SKILL.md) | adapted |
| [godot-build-verify](godot-build-verify/SKILL.md) | own text |
| [godot-camera-system](godot-camera-system/SKILL.md) | combined |
| [godot-code-review](godot-code-review/SKILL.md) | combined |
| [godot-combat-system](godot-combat-system/SKILL.md) | own text |
| [godot-component-system](godot-component-system/SKILL.md) | combined |
| [godot-csharp-godot](godot-csharp-godot/SKILL.md) | renamed |
| [godot-csharp-signals](godot-csharp-signals/SKILL.md) | renamed |
| [godot-cutscenes](godot-cutscenes/SKILL.md) | own text |
| [godot-debug-levers](godot-debug-levers/SKILL.md) | own text |
| [godot-debugging](godot-debugging/SKILL.md) | combined |
| [godot-dedicated-server](godot-dedicated-server/SKILL.md) | combined |
| [godot-dependency-injection](godot-dependency-injection/SKILL.md) | combined |
| [godot-dialogue-manager](godot-dialogue-manager/SKILL.md) | renamed |
| [godot-dialogue-system](godot-dialogue-system/SKILL.md) | combined |
| [godot-dimension-port](godot-dimension-port/SKILL.md) | own text |
| [godot-economy-system](godot-economy-system/SKILL.md) | own text |
| [godot-event-bus](godot-event-bus/SKILL.md) | combined |
| [godot-export-pipeline](godot-export-pipeline/SKILL.md) | combined |
| [godot-feature-seams-and-saves](godot-feature-seams-and-saves/SKILL.md) | adapted |
| [godot-fleet-game-dev](godot-fleet-game-dev/SKILL.md) | adapted |
| [godot-game-audio](godot-game-audio/SKILL.md) | adapted |
| [godot-gameplay-loops](godot-gameplay-loops/SKILL.md) | own text |
| [godot-gdextension](godot-gdextension/SKILL.md) | renamed |
| [godot-gdscript-advanced](godot-gdscript-advanced/SKILL.md) | combined |
| [godot-gdscript-patterns](godot-gdscript-patterns/SKILL.md) | renamed |
| [godot-genre-blueprints](godot-genre-blueprints/SKILL.md) | own text |
| [godot-grill](godot-grill/SKILL.md) | adapted |
| [godot-headless-runs](godot-headless-runs/SKILL.md) | adapted |
| [godot-hfr-hunt](godot-hfr-hunt/SKILL.md) | own text |
| [godot-hud-system](godot-hud-system/SKILL.md) | renamed |
| [godot-input-handling](godot-input-handling/SKILL.md) | combined |
| [godot-inventory-system](godot-inventory-system/SKILL.md) | combined |
| [godot-language-choice](godot-language-choice/SKILL.md) | own text |
| [godot-library](godot-library/SKILL.md) | own text |
| [godot-limboai](godot-limboai/SKILL.md) | renamed |
| [godot-localization](godot-localization/SKILL.md) | renamed |
| [godot-math-essentials](godot-math-essentials/SKILL.md) | renamed |
| [godot-mobile-development](godot-mobile-development/SKILL.md) | combined |
| [godot-multiplayer-basics](godot-multiplayer-basics/SKILL.md) | combined |
| [godot-multiplayer-sync](godot-multiplayer-sync/SKILL.md) | combined |
| [godot-multithreading](godot-multithreading/SKILL.md) | renamed |
| [godot-optimization](godot-optimization/SKILL.md) | combined |
| [godot-particles-vfx](godot-particles-vfx/SKILL.md) | combined |
| [godot-perf-measure](godot-perf-measure/SKILL.md) | adapted |
| [godot-phantom-camera](godot-phantom-camera/SKILL.md) | renamed |
| [godot-physics-system](godot-physics-system/SKILL.md) | combined |
| [godot-pixel-art-pipeline](godot-pixel-art-pipeline/SKILL.md) | adapted |
| [godot-player-controller](godot-player-controller/SKILL.md) | combined |
| [godot-popochiu](godot-popochiu/SKILL.md) | renamed |
| [godot-procedural-generation](godot-procedural-generation/SKILL.md) | combined |
| [godot-project-context](godot-project-context/SKILL.md) | own text |
| [godot-project-setup](godot-project-setup/SKILL.md) | combined |
| [godot-quest-system](godot-quest-system/SKILL.md) | own text |
| [godot-release-and-store](godot-release-and-store/SKILL.md) | adapted |
| [godot-resource-pattern](godot-resource-pattern/SKILL.md) | combined |
| [godot-responsive-ui](godot-responsive-ui/SKILL.md) | renamed |
| [godot-safe-refactor](godot-safe-refactor/SKILL.md) | adapted |
| [godot-save-load](godot-save-load/SKILL.md) | combined |
| [godot-save-security](godot-save-security/SKILL.md) | own text |
| [godot-scene-files](godot-scene-files/SKILL.md) | own text |
| [godot-scene-organization](godot-scene-organization/SKILL.md) | combined |
| [godot-shader-basics](godot-shader-basics/SKILL.md) | combined |
| [godot-sound-design](godot-sound-design/SKILL.md) | own text |
| [godot-state-machine](godot-state-machine/SKILL.md) | combined |
| [godot-test-loop](godot-test-loop/SKILL.md) | adapted |
| [godot-testing](godot-testing/SKILL.md) | combined |
| [godot-tween-animation](godot-tween-animation/SKILL.md) | combined |
| [godot-ui](godot-ui/SKILL.md) | combined |
| [godot-upgrade-tree-design](godot-upgrade-tree-design/SKILL.md) | adapted |
| [godot-version-migration](godot-version-migration/SKILL.md) | own text |
| [godot-visual-verification](godot-visual-verification/SKILL.md) | adapted |
| [godot-xr-development](godot-xr-development/SKILL.md) | combined |
## Clean-room intake: comment-pruning

`comment-pruning` belongs to no phase. It is own text, written clean-room with `skill-intake`. A security sweep read a local source named `comment-removal` (licence class none, sha256 `6df588214ed1`) in a quarantine, one role worker wrote behaviour specs in its own words, and a second role worker that never saw the source wrote the skill from the specs alone. No text or code was copied, so the skill needs no notice file and no runtime download.

The specs the writer worked from and the sweep result are in [docs/cleanroom/comment-pruning/](../docs/cleanroom/comment-pruning/).

| Skill | Kind |
| --- | --- |
| [comment-pruning](comment-pruning/SKILL.md) | own text (clean-room) |


## Clean-room intake: decision-options

`decision-options` belongs to no phase. It is own text, written clean-room with `skill-intake`. A security sweep read https://github.com/kentcdodds/kcd-skills (MIT, commit `21b8959c7b42`) in a quarantine, one role worker wrote behaviour specs in its own words, and a second role worker that never saw the source wrote the skill from the specs alone. No text or code was copied, so the skill needs no notice file and no runtime download.

The specs the writer worked from and the sweep result are in [docs/cleanroom/decision-options/](../docs/cleanroom/decision-options/).

| Skill | Kind |
| --- | --- |
| [decision-options](decision-options/SKILL.md) | own text (clean-room) |


## Clean-room intake: books and workflows

These skills are own text, written clean-room with `skill-intake` in batches of 2 or 3. The Record column names the folder in `docs/cleanroom/` that holds the specs and the sweep result of the batch.

| Skill | Kind | Record |
| --- | --- | --- |
| [agent-evaluation](agent-evaluation/SKILL.md) | own text (clean-room) | [agent-evaluation](../docs/cleanroom/agent-evaluation/) |
| [apple-hig-guide](apple-hig-guide/SKILL.md) | own text (clean-room) | [apple-hig-guide](../docs/cleanroom/apple-hig-guide/) |
| [book-37signals-way](book-37signals-way/SKILL.md) | own text (clean-room) | [book-37signals-way](../docs/cleanroom/book-37signals-way/) |
| [book-blue-ocean-strategy](book-blue-ocean-strategy/SKILL.md) | own text (clean-room) | [book-37signals-way](../docs/cleanroom/book-37signals-way/) |
| [book-brand-story-messaging](book-brand-story-messaging/SKILL.md) | own text (clean-room) | [book-cro-methodology](../docs/cleanroom/book-cro-methodology/) |
| [book-clean-architecture](book-clean-architecture/SKILL.md) | own text (clean-room) | [book-clean-architecture](../docs/cleanroom/book-clean-architecture/) |
| [book-clean-code](book-clean-code/SKILL.md) | own text (clean-room) | [book-clean-architecture](../docs/cleanroom/book-clean-architecture/) |
| [book-cold-start-problem](book-cold-start-problem/SKILL.md) | own text (clean-room) | [book-37signals-way](../docs/cleanroom/book-37signals-way/) |
| [book-continuous-discovery](book-continuous-discovery/SKILL.md) | own text (clean-room) | [book-continuous-discovery](../docs/cleanroom/book-continuous-discovery/) |
| [book-cro-methodology](book-cro-methodology/SKILL.md) | own text (clean-room) | [book-cro-methodology](../docs/cleanroom/book-cro-methodology/) |
| [book-crossing-the-chasm](book-crossing-the-chasm/SKILL.md) | own text (clean-room) | [book-crossing-the-chasm](../docs/cleanroom/book-crossing-the-chasm/) |
| [book-ddia-systems](book-ddia-systems/SKILL.md) | own text (clean-room) | [book-ddia-systems](../docs/cleanroom/book-ddia-systems/) |
| [book-design-everyday-things](book-design-everyday-things/SKILL.md) | own text (clean-room) | [book-design-everyday-things](../docs/cleanroom/book-design-everyday-things/) |
| [book-good-strategy-bad-strategy](book-good-strategy-bad-strategy/SKILL.md) | own text (clean-room) | [book-crossing-the-chasm](../docs/cleanroom/book-crossing-the-chasm/) |
| [book-high-perf-browser](book-high-perf-browser/SKILL.md) | own text (clean-room) | [book-ddia-systems](../docs/cleanroom/book-ddia-systems/) |
| [book-hooked-ux](book-hooked-ux/SKILL.md) | own text (clean-room) | [book-hooked-ux](../docs/cleanroom/book-hooked-ux/) |
| [book-inspired-product](book-inspired-product/SKILL.md) | own text (clean-room) | [book-continuous-discovery](../docs/cleanroom/book-continuous-discovery/) |
| [book-jobs-to-be-done](book-jobs-to-be-done/SKILL.md) | own text (clean-room) | [book-continuous-discovery](../docs/cleanroom/book-continuous-discovery/) |
| [book-lean-analytics](book-lean-analytics/SKILL.md) | own text (clean-room) | [book-lean-analytics](../docs/cleanroom/book-lean-analytics/) |
| [book-lean-startup](book-lean-startup/SKILL.md) | own text (clean-room) | [book-lean-analytics](../docs/cleanroom/book-lean-analytics/) |
| [book-lean-ux](book-lean-ux/SKILL.md) | own text (clean-room) | [book-design-everyday-things](../docs/cleanroom/book-design-everyday-things/) |
| [book-made-to-stick](book-made-to-stick/SKILL.md) | own text (clean-room) | [book-made-to-stick](../docs/cleanroom/book-made-to-stick/) |
| [book-microinteractions](book-microinteractions/SKILL.md) | own text (clean-room) | [book-design-everyday-things](../docs/cleanroom/book-design-everyday-things/) |
| [book-mom-test](book-mom-test/SKILL.md) | own text (clean-room) | [book-lean-analytics](../docs/cleanroom/book-lean-analytics/) |
| [book-monetizing-innovation](book-monetizing-innovation/SKILL.md) | own text (clean-room) | [book-crossing-the-chasm](../docs/cleanroom/book-crossing-the-chasm/) |
| [book-obviously-awesome](book-obviously-awesome/SKILL.md) | own text (clean-room) | [book-cro-methodology](../docs/cleanroom/book-cro-methodology/) |
| [book-pragmatic-programmer](book-pragmatic-programmer/SKILL.md) | own text (clean-room) | [book-pragmatic-programmer](../docs/cleanroom/book-pragmatic-programmer/) |
| [book-refactoring-patterns](book-refactoring-patterns/SKILL.md) | own text (clean-room) | [book-pragmatic-programmer](../docs/cleanroom/book-pragmatic-programmer/) |
| [book-refactoring-ui](book-refactoring-ui/SKILL.md) | own text (clean-room) | [book-refactoring-ui](../docs/cleanroom/book-refactoring-ui/) |
| [book-release-it](book-release-it/SKILL.md) | own text (clean-room) | [book-pragmatic-programmer](../docs/cleanroom/book-pragmatic-programmer/) |
| [book-software-design-philosophy](book-software-design-philosophy/SKILL.md) | own text (clean-room) | [book-clean-architecture](../docs/cleanroom/book-clean-architecture/) |
| [book-team-topologies](book-team-topologies/SKILL.md) | own text (clean-room) | [book-ddia-systems](../docs/cleanroom/book-ddia-systems/) |
| [book-tiny-habits](book-tiny-habits/SKILL.md) | own text (clean-room) | [book-hooked-ux](../docs/cleanroom/book-hooked-ux/) |
| [book-ux-heuristics](book-ux-heuristics/SKILL.md) | own text (clean-room) | [book-refactoring-ui](../docs/cleanroom/book-refactoring-ui/) |
| [book-web-typography](book-web-typography/SKILL.md) | own text (clean-room) | [book-refactoring-ui](../docs/cleanroom/book-refactoring-ui/) |
| [dev-docs-style](dev-docs-style/SKILL.md) | own text (clean-room) | [book-made-to-stick](../docs/cleanroom/book-made-to-stick/) |
| [drift-audit](drift-audit/SKILL.md) | own text (clean-room) | [drift-audit](../docs/cleanroom/drift-audit/) |
| [finish-gate-review](finish-gate-review/SKILL.md) | own text (clean-room) | [apple-hig-guide](../docs/cleanroom/apple-hig-guide/) |
| [incident-runbooks](incident-runbooks/SKILL.md) | own text (clean-room) | [incident-runbooks](../docs/cleanroom/incident-runbooks/) |
| [perf-triage](perf-triage/SKILL.md) | own text (clean-room) | [incident-runbooks](../docs/cleanroom/incident-runbooks/) |
| [property-testing](property-testing/SKILL.md) | own text (clean-room) | [agent-evaluation](../docs/cleanroom/agent-evaluation/) |
| [service-observability](service-observability/SKILL.md) | own text (clean-room) | [incident-runbooks](../docs/cleanroom/incident-runbooks/) |
| [threat-model](threat-model/SKILL.md) | own text (clean-room) | [drift-audit](../docs/cleanroom/drift-audit/) |
| [web-accessibility-audit](web-accessibility-audit/SKILL.md) | own text (clean-room) | [web-accessibility-audit](../docs/cleanroom/web-accessibility-audit/) |
| [web-discoverability](web-discoverability/SKILL.md) | own text (clean-room) | [web-accessibility-audit](../docs/cleanroom/web-accessibility-audit/) |
| [wf-architecture-optimization](wf-architecture-optimization/SKILL.md) | own text (clean-room) | [wf-architecture-optimization](../docs/cleanroom/wf-architecture-optimization/) |
| [wf-create-app](wf-create-app/SKILL.md) | own text (clean-room) | [wf-create-app](../docs/cleanroom/wf-create-app/) |
| [wf-create-website](wf-create-website/SKILL.md) | own text (clean-room) | [wf-create-app](../docs/cleanroom/wf-create-app/) |
| [wf-design-code-architecture](wf-design-code-architecture/SKILL.md) | own text (clean-room) | [wf-architecture-optimization](../docs/cleanroom/wf-architecture-optimization/) |
| [wf-improve-app](wf-improve-app/SKILL.md) | own text (clean-room) | [wf-improve-app](../docs/cleanroom/wf-improve-app/) |
| [wf-improve-code-quality](wf-improve-code-quality/SKILL.md) | own text (clean-room) | [wf-improve-code-quality](../docs/cleanroom/wf-improve-code-quality/) |
| [wf-improve-website](wf-improve-website/SKILL.md) | own text (clean-room) | [wf-improve-app](../docs/cleanroom/wf-improve-app/) |
| [wf-remove-technical-debt](wf-remove-technical-debt/SKILL.md) | own text (clean-room) | [wf-improve-code-quality](../docs/cleanroom/wf-improve-code-quality/) |


## Clean-room intake: ui-refine

`ui-refine` belongs to no phase. It is own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/ui-refine/](../docs/cleanroom/ui-refine/).

| Skill | Kind |
| --- | --- |
| [ui-refine](ui-refine/SKILL.md) | own text (clean-room) |


## Clean-room intake: slide-deck

`slide-deck` belongs to no phase. It is own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/slide-deck/](../docs/cleanroom/slide-deck/).

| Skill | Kind |
| --- | --- |
| [slide-deck](slide-deck/SKILL.md) | own text (clean-room) |


## Skill graph

Each skill has a logic graph in `skills/<skill-name>/graph/logic.yaml`: its triggers, scenes with steps (or topics), typed links to other skills and findings. `horch skills read <id>` prints it after `SKILL.md` as a step map, and `--raw` prints `SKILL.md` alone. `horch skills graph check` validates every graph and `horch skills graph gaps` ranks what is missing. [docs/recipes/add-skill-graph.md](../docs/recipes/add-skill-graph.md) has the steps.

`graph/` is metadata of horch, not copied text:

- It is outside the `verbatim: true` file check. No `copied_files` entry lists it.
- Its bytes do not count in the size budget, and its `.yaml` files pass the text-only rule.
- It is outside `content_digest`, so editing it never makes the graph stale. It is inside `digest`, and the build still compiles it into the binary and every materialized bundle.
- `horch teammates --check` fails on a bundled skill that no built-in teammate links.

## Clean-room intake: evidence-investigation

`evidence-investigation`, `literature-survey`, `long-text-digest`, `plain-explanation`, `research-ground-rules` and `source-matrix` belong to no phase. They are own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/evidence-investigation/](../docs/cleanroom/evidence-investigation/).

| Skill | Kind |
| --- | --- |
| [evidence-investigation](evidence-investigation/SKILL.md) | own text (clean-room) |
| [literature-survey](literature-survey/SKILL.md) | own text (clean-room) |
| [long-text-digest](long-text-digest/SKILL.md) | own text (clean-room) |
| [plain-explanation](plain-explanation/SKILL.md) | own text (clean-room) |
| [research-ground-rules](research-ground-rules/SKILL.md) | own text (clean-room) |
| [source-matrix](source-matrix/SKILL.md) | own text (clean-room) |

## Clean-room intake: claim-source-check

`claim-source-check` and `paper-code-check` belong to no phase. They are own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/claim-source-check/](../docs/cleanroom/claim-source-check/).

| Skill | Kind |
| --- | --- |
| [claim-source-check](claim-source-check/SKILL.md) | own text (clean-room) |
| [paper-code-check](paper-code-check/SKILL.md) | own text (clean-room) |

## Clean-room intake: document-preview

`document-preview`, `research-manuscript`, `research-records` and `session-lookup` belong to no phase. They are own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/document-preview/](../docs/cleanroom/document-preview/).

| Skill | Kind |
| --- | --- |
| [document-preview](document-preview/SKILL.md) | own text (clean-room) |
| [research-manuscript](research-manuscript/SKILL.md) | own text (clean-room) |
| [research-records](research-records/SKILL.md) | own text (clean-room) |
| [session-lookup](session-lookup/SKILL.md) | own text (clean-room) |

## Clean-room intake: research-critique

`research-critique` belongs to no phase. It is own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/research-critique/](../docs/cleanroom/research-critique/).

| Skill | Kind |
| --- | --- |
| [research-critique](research-critique/SKILL.md) | own text (clean-room) |

## Clean-room intake: experiment-reproduction

`experiment-reproduction`, `isolated-experiment-runs`, `metric-search-loop` and `training-recipe-finder` belong to no phase. They are own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/experiment-reproduction/](../docs/cleanroom/experiment-reproduction/).

| Skill | Kind |
| --- | --- |
| [experiment-reproduction](experiment-reproduction/SKILL.md) | own text (clean-room) |
| [isolated-experiment-runs](isolated-experiment-runs/SKILL.md) | own text (clean-room) |
| [metric-search-loop](metric-search-loop/SKILL.md) | own text (clean-room) |
| [training-recipe-finder](training-recipe-finder/SKILL.md) | own text (clean-room) |

## Clean-room intake: document-reading

`document-reading`, `model-hub-lookup`, `paper-reading`, `scholarly-search` and `web-evidence-search` belong to no phase. They are own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/document-reading/](../docs/cleanroom/document-reading/).

| Skill | Kind |
| --- | --- |
| [document-reading](document-reading/SKILL.md) | own text (clean-room) |
| [model-hub-lookup](model-hub-lookup/SKILL.md) | own text (clean-room) |
| [paper-reading](paper-reading/SKILL.md) | own text (clean-room) |
| [scholarly-search](scholarly-search/SKILL.md) | own text (clean-room) |
| [web-evidence-search](web-evidence-search/SKILL.md) | own text (clean-room) |

## Clean-room intake: research-quality-evals

`research-quality-evals` belongs to no phase. It is own text, written clean-room with `skill-intake`.

The specs the writer worked from and the sweep result are in [docs/cleanroom/research-quality-evals/](../docs/cleanroom/research-quality-evals/).

| Skill | Kind |
| --- | --- |
| [research-quality-evals](research-quality-evals/SKILL.md) | own text (clean-room) |

