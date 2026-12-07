# Spec: Clean-Room Application Recreation (`recreate`)

## Problem Statement

The fleet already ships `skill-intake` (directed by `skill-importer`), which takes a third-party skill repository through a security sweep, a three-side clean-room rewrite (`C` contaminated, `D` drafts, `K` clean), two gates (GATE 1 and GATE 2), and an install. That pipeline works for skill repositories, but it breaks down on real applications:

- It recognizes only skill folders containing `SKILL.md` and stops with an error on any repository that has none.
- Its security scanner treats every source file as untrusted agent instructions, planning removal or standard-library replacement for normal application behaviors such as HTTP requests, build scripts, configuration reads, copyright headers, and declared dependencies.
- It runs one role worker at a time per task, keeps only one writer report and one reviewer report per task, and aborts the entire run when a single unit fails GATE 2.
- It forbids executing anything from the outside source and has no browser observation, scenario capture, or offline stand-in backend, so it cannot observe how a live repository or web application behaves.
- It has no concept of an application capability list, no GATE 1 selection step where the operator chooses which capabilities to build, no dependency-ordered unit graph, and no command to compare an outside app's capabilities against an internal app's capabilities as the outside project evolves.
- Its overlap check covers only 11 code file extensions with raw n-grams and misses identifier-renamed copies, multi-line runs, and copied data tables.

When the operator previously recreated an application by hand without tooling, there was no quarantine, no leakage scan on behavior specs before clean writers read them, no dependency graph, no isolated parallel clean-room roles, and no integrated copied-text gate. Over half the resulting files tripped a post-build similarity check.

The operator wants a clean-room recreation capability built inside this repository so they can point a dedicated fleet persona at an outside git repository or web application, review its capabilities and licences, select which capabilities to build, and receive a standalone internal app in a new git repository that delivers those capabilities with passing behavior tests — without depending on the outside project, without running any third-party tool except the operator's installed Google Chrome, and without changing how `skill-intake` harvests skills.

## Solution

Add a second bundled skill — proposed name **`app-recreate`** — built on the shared intake library (`intakelib`), directed by a new offered controller persona (**`app-recreator`**), and adding one new contaminated-side role persona (**`intake-observer`**) alongside the five existing intake role personas (`intake-auditor`, `intake-analyst`, `intake-sanitizer`, `intake-writer`, `intake-reviewer`). The existing `skill-intake` skill and `skill-importer` persona remain unchanged for safe skill harvests.

From the operator's perspective, the workflow has six stages:

1. **Acquire and inventory an outside app**:
   - The operator points `app-recreator` at either a **git repository with source** (local folder, git URL, or archive) or a **web app with its JavaScript bundle** (live origin observed through Chrome, or an offline captured traffic/bundle archive).
   - The tool acquires the outside source into a read-only quarantine on the contaminated side (`C`), records Git identity or origin identity and a tree digest, scans licences across all packages and manifests, inventories non-code assets (images, fonts, sound, product copy) into an asset manifest without copying them, and builds a coarse per-language import graph using an own standard-library tokenizer (no third-party parser).
   - For a web app (or a runnable repository), contaminated-side **observer** workers run in parallel — each with its own sandboxed run directory and, for web apps, its own isolated tab in the one shared headless Chrome instance — to observe behavior, capture redacted network traffic and loaded scripts, decode source maps, and draft one repeatable **scenario** per capability.
2. **Stop at GATE 1 for operator decisions**:
   - The tool produces a **capability list** naming every discovered capability, its behavior rule, its dependencies, its required asset slots, and any coverage unknowns, alongside the full licence summary and security triage report.
   - The pipeline stops at GATE 1. The operator decides whether to continue or stop after reviewing the licences, marks each capability as `build`, `later`, or `never`, names the target language for the internal app (default: primary language of the outside source), and names the destination folder for the internal app's new git repository (outside this repository).
3. **Cross the clean-room wall unit by unit**:
   - Every capability marked `build` becomes one **unit** with its own record on `C`, `D`, and `K`, scheduled in dependency wave order.
   - Parallel **analyst** workers on `C` write one behavior-only unit spec per capability, carrying observable rules, state transitions, UI surfaces, test seams, coverage unknowns, asset references, and redacted scenario vectors — never source code, source paths, or private identifiers.
   - **Sanitizer** workers on `D` and the mechanical leakage scanner verify every draft before handoff to `K`, stripping provenance and recording SHA-256 digests.
   - For web apps, the tool derives a local **stand-in backend** from the redacted traffic recording so clean-side scenario tests replay offline with the external network off.
4. **Build and verify in parallel on the clean side**:
   - A clean-side shared contract step establishes the internal app's own module layout, shared types, test seams, and build/test commands in fresh internal names before parallel writers begin.
   - Independent units in each dependency wave run in parallel through clean **writer** workers and fresh **reviewer** workers, each with its own per-unit report, verification log, and scoped domain write set.
   - Sandboxed offline verification runs each unit's capability tests and scenario replays (against the local stand-in backend for web apps). An internal app passes by **capability** — when it provides the capability and its behavior test passes — even when its output formatting, names, and layout differ from the outside app.
5. **Enforce per-unit GATE 2 with copied-text checking**:
   - GATE 2 evaluates each unit independently: handoff integrity, reviewer coverage, sandboxed capability test results, application-adapted security re-sweep, domain snapshot isolation, and a multi-language **copied-text check** (combining n-gram overlap, identifier-normalized token similarity, consecutive identical line runs, and data-value runs).
   - A failing unit enters a bounded clean-side fix loop (at most 3 iterations) driven by a source-blind fix list naming only clean-side files, line ranges, and check kinds. If a unit still fails GATE 2, only that unit stops and its downstream dependents are marked `blocked`; all independent units continue.
6. **Export and evolve over time**:
   - All GATE-2-passed units are exported to the operator's destination folder as a standalone git repository with its own internal capability list and an asset checklist for the operator to supply, with zero copied third-party assets or third-party licence files.
   - Whenever the outside project gains new commits, the operator runs the **capability comparison** command on the outside app's new capability list and the internal app's capability list. The command reports three groups — `only-outside`, `only-inside`, and `in-both` — so the operator can selectively grow the internal app without ever coupling it to the outside project.

## User Stories

### Skill harvest preservation

1. As an operator, I want `skill-intake` and `skill-importer` to keep their exact existing pipeline, gates, exit codes, and output format, so that harvesting third-party skills works identically after the shared library grows.
2. As an operator, I want `skill-importer` to remain unable to spawn `intake-observer` or execute any quarantined skill file, so that skill harvests keep their strict never-run-source security guarantee.
3. As an operator, I want `app-recreate` tasks to store their `C`, `D`, and `K` roots under their own state base separate from `skill-intake`, so that application recreation state never collides with skill harvest state.

### Acquisition and inventory

4. As an operator, I want to point `app-recreator` at a local folder, a git repository URL, or an archive containing application source code, so that I can recreate an outside app from its source repository.
5. As an operator, I want `app-recreate` to clone or copy the outside repository into a read-only quarantine with git hooks, symlinks, submodules, and LFS smudge disabled, recording the commit identity and a canonical tree digest, so that untrusted source bytes cannot execute during acquisition and every observation ties to an exact revision.
6. As an operator, I want `app-recreate` to support larger file-count and total-byte caps than skill harvests while still enforcing hard per-file limits, symlink refusal, and path-traversal checks, so that medium and large application repositories are admitted safely.
7. As an operator, I want `app-recreate` to classify every inventoried file by language and role (source, config, manifest, test, asset, vendor, generated, unknown) without stopping when no `SKILL.md` exists, so that any standard application repository can be indexed.
8. As an operator, I want `app-recreate` to extract declared dependencies and licence metadata across all packages and manifests in a repository (including monorepos and ecosystems beyond JavaScript, Python, and Rust), so that I see the full dependency and licence picture before deciding to proceed.
9. As an operator, I want `app-recreate` to inventory non-code assets (images, icons, fonts, audio, video, static product copy) into an asset manifest describing each asset's logical slot and technical constraints without copying its bytes to the clean side, so that I know which assets I need to supply for the internal app.
10. As an operator, I want `app-recreate` to build a coarse import graph for each supported language using its own standard-library tokenizer with zero third-party parser libraries, so that unit dependencies are discovered without introducing external supply-chain dependencies.
11. As an operator, I want the coarse tokenizer to ignore import-like text inside string literals and comments, so that documentation or test strings do not create false dependency edges.
12. As an operator, I want `app-recreate` to detect dependency cycles in the coarse import graph and report them explicitly before GATE 1, handling cycles deterministically during unit ordering, so that cyclic codebases never cause infinite loops or failed builds.

### Sandboxed observation of outside apps

13. As an operator, I want contaminated-side `intake-observer` workers to run an outside repository's program or local server inside an OS sandbox to record its observable behavior, so that capabilities are grounded in real execution rather than guesswork.
14. As an operator, I want several `intake-observer` workers to run outside app instances at the same time, each with its own isolated run directory, temporary folder, and ephemeral loopback port, so that parallel observations never corrupt each other's state or files.
15. As an operator, I want the sandboxed runner to deny reads of `D`, `K`, other tasks, and credential folders, deny writes outside the worker's own run directory, deny external network traffic by default, and pass a scrubbed environment with no credentials or fleet variables, so that a hostile or buggy outside app cannot exfiltrate secrets or cross trust walls.
16. As an operator, I want the sandboxed runner to launch every outside process without a shell in its own process group, enforce wall-clock and output-size limits, and terminate the entire process group cleanly on exit or timeout, so that no runaway outside process survives an observation run.
17. As an operator, I want the sandboxed runner to refuse execution with a typed error when no OS sandbox is available on the host, so that an outside program never runs unsandboxed by silent fallback.
18. As an operator, I want every observation output (stdout, stderr, HTTP transactions, DOM snapshots, storage snapshots) to pass deterministic secret redaction covering credential headers, URL credentials, and declared secrets in plain, URI, JSON, hex, and base64 encodings, so that no credential ever enters a scenario or reaches the clean side.

### Web observation and Chrome DevTools Protocol client

19. As an operator, I want to point `app-recreator` at a live web application origin (or an offline captured traffic/HAR/bundle archive) so that I can recreate a web app even when I do not have its source repository.
20. As an operator, I want `app-recreate` to drive only the Google Chrome already installed on my machine through our own standard-library Chrome DevTools Protocol client, with zero Playwright, Puppeteer, or other third-party browser tools, so that the fleet honors the Chrome-only exception to the zero-third-party-tools rule.
21. As an operator, I want all concurrent workers observing a web app to share one headless Chrome instance (reusing `horch browser` when available, with `MacAppCodeSignClone` disabled) while each worker opens its own isolated browser context (`disposeOnDetach: true`) and its own tab, so that memory stays bounded and cookies, storage, and recordings never mix between workers.
22. As an operator, I want an observer worker disconnecting or crashing to dispose only its own browser context and tab and never close the shared Chrome instance, so that other active workers and fleet browser tools continue uninterrupted.
23. As an operator, I want the Chrome client to enforce an origin allowlist, strip credentials from recorded URLs, correlate CDP replies by command ID (including out-of-order replies), fail cleanly on malformed wire JSON, and time out stalled commands, so that live captures are safe and deterministic.
24. As an operator, I want web observation to capture page navigation timelines, DOM structure, console and runtime errors, seeded and resulting browser storage, HTTP and WebSocket traffic, viewport screenshots, and all loaded JavaScript script bodies with SHA-256 provenance, so that both visual/interactive behavior and frontend structure are recorded.
25. As an operator, I want `app-recreate` to decode source maps (when present in a web capture or bundle) using an own bounded VLQ decoder and recover coarse bundle module relationships without running external bundlers or decompilers, so that frontend capabilities can be grouped cleanly into units.
26. As an operator, I want an `intake-observer` worker to draft one repeatable scenario per capability from observed interactions and report every discovered route or entry point that no scenario reached as an explicit coverage unknown, so that clean writers know exactly what was observed and what was not.

### Stand-in backend for offline web replay

27. As an operator, I want `app-recreate` to infer an API operation surface and basic stateful read/write/delete rules from redacted recorded web traffic, so that a rebuilt web frontend can be tested without talking to the outside server.
28. As an operator, I want the tool to package that inferred model into a local stand-in backend served on loopback with external network disabled, so that recorded scenarios replay deterministically offline during clean-side verification.
29. As an operator, I want the stand-in backend generator to refuse unredacted captures and to report which endpoints are modeled statefully, replayed statically, or unmodeled, so that coverage gaps are never hidden.

### Capability list and GATE 1 operator control

30. As an operator, I want `app-recreate` to compile a structured capability list for the outside app — listing each capability's ID, summary, behavior rules, acceptance test criteria, dependencies, asset needs, and coverage unknowns — before any clean-side work begins, so that I have full visibility into what the outside app does.
31. As an operator, I want the pipeline to stop at GATE 1 and show me the complete licence summary across all packages and manifests of the outside app, so that I decide whether to continue or stop rather than having the tool silently guess my licence tolerance.
32. As an operator, I want to mark each capability at GATE 1 as `build`, `later`, or `never`, so that the fleet builds only the capabilities I want and skips everything else.
33. As an operator, I want to choose the target programming language for the internal app at GATE 1 — defaulting to the primary language of the outside source — so that I can recreate an app in the same language or port it to a preferred stack.
34. As an operator, I want to name the destination path for the new internal app's git repository at GATE 1 (and have the tool refuse any path inside `multi-herdr`), so that the internal app always lives in its own independent repository.
35. As an operator, I want GATE 1 to require my explicit proceed decision and at least one `build` capability before any clean-room handoff or build stage can run, so that no code is written without operator approval.

### Clean-room wall, behavior specs, and parallel unit build

36. As an operator, I want each capability marked `build` to become one unit with its own brief, draft spec, handed-off spec, writer report, reviewer report, verification log, fix list, and GATE 2 verdict, so that multi-capability applications scale cleanly across many workers and sessions.
37. As an operator, I want `intake-analyst` workers to write behavior-only unit specs that capture given/when/then behaviors, state models, UI screens and controls, test seams, coverage unknowns, asset references, and redacted scenario vectors without any source code, source paths, or private source identifiers, so that clean writers have everything needed to build the capability without contamination.
38. As an operator, I want `intake-sanitizer` and the mechanical leakage scanner to inspect every unit spec, context file, and scenario vector before handoff from `D` to `K`, blocking any source-identifier leakage, sampled source shingles, code listings, `C` paths, or unredacted secrets, so that zero source text crosses the clean-room wall.
39. As an operator, I want the leakage scanner to support typed data-example payloads and structured scenario vectors checked against fingerprints and secret rules without false-positive rejections on valid JSON data, so that concrete test vectors can cross safely.
40. As an operator, I want a clean-side shared contract to be written on `K` before parallel writers start, defining the internal app's own module structure, shared interfaces, test seams, and build/test commands in fresh internal names, so that parallel writers produce compatible units that integrate cleanly.
41. As an operator, I want independent units in the same dependency wave to build and review in parallel across multiple `intake-writer` and `intake-reviewer` workers while enforcing per-unit domain snapshot write sets, so that large apps build faster without weakening the trust walls.
42. As an operator, I want a resume/status command that reads on-disk unit states and dependency waves and reports the exact next actions, so that long recreation runs survive session handoffs and compactions without losing progress.

### Capability-based verification and copied-text gate

43. As an operator, I want similarity between the outside app and the internal app to be measured by capability — passing when the internal app implements the capability's behavior rules and its tests pass, even if output formatting, internal names, and UI layout differ — so that clean-room implementations are free to use original design and wording.
44. As an operator, I want the application-code security re-sweep in GATE 2 to keep all never-acceptable rules (prompt injection smuggling, credential exfiltration, decode-then-run, prohibited API key access) while permitting legitimate declared application behaviors (HTTP calls, config env reads, build files, vetted dependencies), so that real applications can pass GATE 2 safely.
45. As an operator, I want GATE 2 to run an integrated copied-text check comparing each rebuilt unit against the outside source across all supported languages using n-gram overlap, identifier-normalized token similarity, consecutive identical line runs, and data-value runs, so that renamed-identifier copies and pasted data tables are caught before export.
46. As an operator, when the copied-text check or security re-sweep fails a unit, I want GATE 2 to write a unit fix list on `K` naming only the clean-side file, line range, and check kind (never source text, source paths, or matched excerpts) and allow up to 3 writer fix iterations for that unit, so that the clean writer can rewrite flagged lines without ever seeing the outside source.
47. As an operator, when one unit still fails GATE 2 after its fix iterations, I want only that unit to stop and its transitive dependents to be marked `blocked`, while all independent units continue and complete, so that one hard or failing capability does not throw away an entire multi-unit run.
48. As an operator, I want the final report to list every unit's exact outcome (`passed`, `failed`, `blocked`, `later`, `never`), its failure or block reason, its verification logs, and its coverage unknowns, so that I know precisely what was built and what still needs attention.

### Export to internal repository and capability comparison

49. As an operator, I want `app-recreate` to export only GATE-2-passed units (verifying each file's SHA-256 against the unit's GATE 2 record) into my chosen destination directory, initialize a git repository there, and create a clean commit, so that I receive a ready-to-own internal app repository.
50. As an operator, I want the exported internal app repository to include its generated internal capability list and an asset manifest listing every asset slot I need to supply, and to contain zero copied third-party assets, zero copied third-party licence or notice files, and zero runtime dependencies on the outside project, so that ownership boundaries stay clean.
51. As an operator, I want one capability comparison command that reads two capability lists (an outside app's list and an internal app's list, or two revisions of an outside app) and reports three groups — `only-outside`, `only-inside`, and `in-both` (with changed/unchanged status) — so that I can track how the two apps compare.
52. As an operator, when the outside project gets a new commit, I want to re-run capability extraction and capability comparison against my internal app and feed the new or changed `only-outside` capabilities into a new GATE 1 selection, so that I can grow my internal app incrementally over time.

### Security, roster, and testability

53. As an orchestrator, I want `app-recreator` to appear in the offered roster with a concise one-line description while `intake-observer` remains hidden (`offered: false`, spawned only by `app-recreator` via `recreate spawn` with `--exact`), so that only the recreation controller can start contaminated observers.
54. As a developer running the repository gate, I want all `app-recreate` tests to use hand-written fixtures (never running external bundlers or build tools to generate fixtures) and to run zero third-party programs except Chrome in the Chrome-client tests, so that the test suite stays hermetic, deterministic, and compliant with the supply-chain policy.
55. As a developer running the Chrome-client tests, I want a real-Chrome test that runs 2 concurrent workers on 2 isolated tabs of 1 Chrome instance and verifies they get separate recordings without leaking storage or closing the browser, so that multi-worker browser isolation is proven end-to-end.

## Test Seams

Every behavior is verified at 3 high-level seams — 2 existing seams reused directly, and 1 narrow new seam strictly for the Chrome DevTools Protocol transport:

1. **Seam 1 (Existing — Primary): Isolated Python CLI seam (`python3 -I -B`) with temporary `HOME` and `XDG_STATE_HOME`**
   - Reuses the exact subprocess CLI harness of the existing `skill-intake` Python test suite (isolated temp `HOME`, `XDG_STATE_HOME`, scrubbed `*_API_KEY` and fleet environment variables, zero bytecode written into skill directories).
   - Drives both `intake` (verifying 100% unchanged skill-harvest behavior across the entire existing suite) and the new `recreate` CLI end-to-end over hand-written fixtures: full repository recreation pipeline, coarse multi-language tokenizer and import graph, GATE 1 selection, leakage-wall enforcement, per-unit GATE 2 failure isolation, copied-text detection, sandboxed parallel runner, secret redaction, offline stand-in backend replay, destination git repo export, and capability comparison.
   - **Why this seam**: Testing through the CLI exercises schema validation, state persistence, trust-wall boundaries, exit codes, and JSON/human output contracts together without coupling tests to internal library functions.
2. **Seam 2 (Existing): Rust roster and bundled-skill catalog validation seam**
   - Reuses the existing `horch-core` intake-roster security tests, skills-catalog tests, and `horch teammates --check`.
   - Verifies static frontmatter confinement for `app-recreator`, `intake-observer`, `skill-importer`, and the 5 shared `intake-*` personas (`offered`, `horch_access`, `spawn_only`, `disallowed_tools`, `sandbox` read/write/deny sets, `fallbacks: []`, no subagents), plus `copied.json` and bundle exemptions for `app-recreate`.
   - **Why this seam**: Trust walls and spawn grants are enforced by `horch`'s Rust launch builder; testing them at the existing roster seam guarantees no persona can drop its sandbox or cross sides.
3. **Seam 3 (New — Narrow): Loopback CDP debugger endpoint seam on the Chrome client**
   - The Chrome DevTools Protocol client resolves its WebSocket debugger URL through a single injectable endpoint configuration (defaulting to `horch browser endpoint`, or accepting an explicit loopback URL).
   - **Why this seam**: Hermetic tests point the client at an in-process Python loopback mock CDP server to test WebSocket framing, out-of-order command ID correlation, malformed JSON handling, origin allowlisting, URL credential stripping, `disposeOnDetach: true` context creation/disposal, and network/DOM/script capture with 0 Chrome processes. Dedicated Chrome-client integration tests point the same client at 1 real shared headless Chrome instance to verify 2 concurrent workers using 2 isolated tabs produce completely separate recordings.

## Implementation Decisions

### 1. Skill, persona, and state-base architecture

- **Second skill on the shared library**: Create a new own-text bundled skill **`app-recreate`** with its own CLI entrypoint (`recreate`), role prompts for application recreation, and JSON schemas. Keep `skill-intake` and its `intake` CLI completely unchanged for skill harvests. Share the core `intakelib` package between both skills without duplicating library code: `app-recreator` and the role personas list both skills in their bundle so the `recreate` launcher resolves `intakelib` beside the sibling skill while setting `sys.dont_write_bytecode = True` (ADR 0169).
- **Proposed persona names** (following the `<domain>-<role>` and `intake-*` roster conventions):
  - **`app-recreator`** (offered everywhere; Claude Opus, high effort; `horch_access: full`; no fallback harness; no subagents; Read denied on quarantine paths; `spawn_only` limited to `intake-auditor`, `intake-observer`, `intake-analyst`, `intake-sanitizer`, `intake-writer`, `intake-reviewer`).
  - **`intake-observer`** (`offered: false`; Claude Opus, medium effort; `horch_access: report`; no fallback harness; no subagents; no web-fetch/web-search/MCP tools; sandbox allows reading `C` and writing only `C/runs/` and `C/status/` under the `app-recreate` state base, denying `D`, `K`, and credential directories).
  - **`skill-importer`** keeps its existing role and explicitly lists only the 5 non-observer `intake-*` personas in `spawn_only` so a skill harvest can never spawn `intake-observer`.
  - The 5 existing `intake-*` personas expand their static sandbox allow/deny rules symmetrically to cover both the `skill-intake` state base and the `app-recreate` state base while keeping each side strictly isolated from the other two sides under both bases.
- **Separate state base**: In fleet mode, `app-recreate` uses `~/.local/state/app-recreate/` (with side roots `contaminated/<task>`, `drafts/<task>`, `clean/<task>`, mode `0700`, opaque task IDs carrying no source name). In tests and standalone runs, the base is overridable and is refused inside agent config directories, synced folders, or the current git repository.
- **Strict repository constraints**: Standard-library Python 3.11+ only for the CLI and library, zero new Rust crate dependencies, zero code comments (ADR 0004), and zero reads, writes, or dependencies on prohibited API key environment variables (ADR 0008).

### 2. External-imports specification update

- Update the external-imports specification to document:
  - Application-code clean-room recreation rules (quarantine, sandboxed observation, capability selection at GATE 1, per-unit clean-room rebuild, copied-text gate, asset non-copying, and export to an external internal git repository).
  - The operator-approved Chrome exception to D1: the operator's already-installed Google Chrome (1 shared instance, 1 isolated tab per worker, driven by our own CDP client) is the only third-party program permitted during web observation and Chrome-client tests.

### 3. Acquisition, inventory, and coarse multi-language import graph

- **Target kinds (version 1)**:
  - `repo`: local directory, git repository URL (supporting any standard git host over HTTPS/SSH allowed by the controller's network policy, cloned shallowly with hooks, symlinks, submodules, and LFS smudge off, removing `.git/` after recording commit identity), or archive (`.zip`, `.tar`, `.tar.gz`, `.tgz` with transactional bounded extraction and path-traversal refusal).
  - `web`: live HTTP/HTTPS origin observed via Chrome (with explicit origin allowlist) or offline web capture input (saved HAR archive or local bundle folder).
- **Canonical inventory and digests**:
  - Walk the quarantined tree without following symlinks (ADR 0187), recording a canonical directory tree digest (sorted by path bytes, encoding member type, relative path, and file SHA-256; omitting the digest and marking coverage partial if any read limit is hit).
  - Classify every file by language and role (`source`, `config`, `manifest`, `test`, `asset`, `vendor`, `generated`, `unknown`).
  - Raise default acquisition caps for application repositories (while allowing CLI overrides and enforcing per-file byte limits so untrusted inputs cannot exhaust memory).
- **Licence and dependency inventory**:
  - Scan every manifest (`package.json`, `Cargo.toml`, `pyproject.toml`, `go.mod`, `pom.xml`, `build.gradle`, `*.gemspec`, `composer.json`, `*.csproj`, `Package.swift`) and licence file (`LICENSE*`, `COPYING*`, `NOTICE*`) across the repository root and all subpackages.
  - Record declared dependencies (scrubbing any embedded URL credentials) and licence classifications without automatically aborting GATE 1 on copyleft, missing, or restrictive licences — instead surfacing the complete licence report to the operator at GATE 1 so the operator decides to continue or stop.
- **Asset manifest**:
  - Detect non-code assets (images, fonts, audio, video, static product copy) and write an asset manifest recording each asset's logical slot ID, kind, and technical constraints (such as format or dimensions where safely inspectable). Never copy asset bytes across `D` or into `K` or the destination repository.
- **Coarse multi-language tokenizer and import graph**:
  - Implement a standard-library lexical tokenizer per language family that strips comments and distinguishes string literals from code before scanning import/include/use/require/mod statements across JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++, C#, Ruby, PHP, Lua, and Shell.
  - Resolve local/relative imports to quarantined files to produce a coarse file dependency graph, then project file edges onto discovered capabilities to form the unit dependency graph.
  - Compute dependency waves via topological sort. Detect strongly connected components (cycles), report them explicitly in the GATE 1 packet, and resolve cycles deterministically (grouping tightly coupled cycle files into one unit or extracting a shared contract edge) so wave ordering always succeeds.
  - Remove the 20,000-identifier cap on source fingerprinting by using bounded streaming accumulation so large repositories retain full identifier and shingle coverage.

### 4. Application-code security sweep and GATE 1 contract

- **Application triage profile**:
  - Separate application-code triage rules from skill-harvest triage rules inside `intakelib` so skill harvests remain untouched.
  - Preserve all never-acceptable rules (hidden prompt-injection / invisible / bidi / tag-character smuggling, credential/keychain/full-environment exfiltration, decode-then-run, prohibited API key access, and malicious-intent abort).
  - Treat normal application constructs (network clients, app config environment reads, build scripts, source copyright headers, declared dependencies) as recorded facts and declared capabilities rather than automatic removal or opaque-abort findings.
- **Capability list schema**:
  - Store the outside app's capability list on `C` as schema-validated JSON containing: target metadata (target kind, identity, revision/origin, tree digest, primary language), licence report, asset manifest reference, global coverage unknowns, and an ordered list of capabilities.
  - Each capability carries: stable `capability_id`, `title`, `summary`, `behaviors` (given/when/then rules), `acceptance_criteria` (capability-level test conditions independent of exact layout/names), `depends_on` (other capability IDs), `evidence_files` (contaminated-only provenance, never handed off), `unknowns`, `asset_slots`, and `decision` (`pending`, `build`, `later`, `never`).
- **GATE 1 operator pause**:
  - Present the capability list, licence summary, asset manifest, security summary, detected primary language, and any dependency cycles to the operator and pause.
  - Accept the operator's GATE 1 decision artifact specifying: `proceed` (`true`/`false`), `target_language` (default: primary language of outside source), `destination_path` (absolute path outside `multi-herdr`), `dependency_policy` (`stdlib-only`, `approved-list`, or `any-vetted` with optional allowed list), and per-capability dispositions (`build`, `later`, `never`).
  - Refuse all clean-room build stages unless `proceed` is `true`, `destination_path` is valid and outside this repository, and at least one capability is marked `build`.

### 5. Sandboxed runner and secret redaction

- **Sandboxed outside-app runner**:
  - Extend the existing OS sandbox wrapper (`sandbox-exec` on macOS, `bwrap` on Linux) with an observation-run profile distinct from the clean-side verification profile.
  - Allocate one unique run directory per invocation under `C/runs/<run-id>/` (containing a private working directory, isolated temp dir, stdout/stderr logs, and captured artifacts) so multiple workers can execute the outside app concurrently without colliding.
  - Deny reads of `D`, `K`, other tasks, and host credential directories; deny writes outside the worker's own run directory and `/dev/null`; scrub the launch environment (passing only minimal runtime variables plus a run ID); block external network access by default, permitting loopback (`127.0.0.1`) only when observing a local app server or talking to the local Chrome debugging socket.
  - Launch processes with no shell in a detached process group/session (ADR 0065), enforce wall-clock timeout and output-byte budgets, and guarantee process-group termination (`SIGTERM`, bounded grace wait, then `SIGKILL`) on exit, timeout, or abort. Record exit status, bounded output, and cleanup status separately so primary evidence survives cleanup errors.
  - Refuse execution with a typed exit code whenever no OS sandbox is available on the host.
- **Secret redaction engine**:
  - Apply deterministic redaction to every observation artifact (terminal output, HTTP requests/responses, URLs, DOM snapshots, storage snapshots, scenario files) before writing scenario artifacts.
  - Match credential headers (`Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie`) case-insensitively, strip URL userinfo credentials, redact common token patterns, and replace any declared secret values across plain, URI-encoded, JSON-escaped, hex, UTF-16, and base64 spellings, merging overlapping spans and suppressing output if a concatenation would reconstruct a declared secret.

### 6. Chrome DevTools Protocol client and web observation

- **Own CDP client**:
  - Implement a standard-library Python CDP client over loopback HTTP (`/json/version`, `/json/list`) and RFC 6455 WebSocket framing over standard `socket`.
  - Resolve the single shared Chrome debugger endpoint from `horch browser endpoint` by default (inheriting `MacAppCodeSignClone` disabled per ADR 0005, bounded start/stop retries per ADR 0194, and the fleet's idle-stop supervisor), or use an explicit injected endpoint URL (test seam), or manage 1 shared headless Chrome behind a directory lock when `horch` is absent.
  - Enforce 1 isolated tab per worker: call `Target.createBrowserContext` with `disposeOnDetach: true`, call `Target.createTarget` scoped to that `browserContextId`, perform all navigation, network, DOM, storage, script, and screenshot calls inside that session, and call `Target.disposeBrowserContext` on teardown. Never use the default browser context and never send `Browser.close` to the shared browser.
  - Correlate replies strictly by command ID (supporting out-of-order responses, ignoring unknown IDs), fail cleanly on malformed wire JSON (notifying each subscriber once), honor per-command timeouts, and refuse sends after close.
- **Web observation and bundle recovery**:
  - Enforce an explicit origin allowlist on every navigation and request recording; strip credentials from all recorded URLs while keeping exact remaining URL spelling.
  - Capture navigation timelines, passive DOM structure, console/runtime diagnostics, browser storage state (with pre-script storage seeding for repeatable scenarios), HTTP request/response transactions (with redirect chains, sorted headers, bounded bodies), WebSocket frames, and viewport screenshots (PNG header validated, height capped per ADR 0194).
  - Export loaded script bodies with independent SHA-256 verification and decode source maps using an own bounded VLQ decoder (resolving `sourceRoot`, UTF-16 columns, rejecting malformed VLQ or overflow).
  - Support offline import of saved HAR files and bundle archives without running Chrome.
  - Execute declarative scenario steps (navigate, click, input, wait, assert observable DOM/network/storage condition) with step-level evidence capture; cancel later steps on action failure while retaining completed observations and running cleanup.

### 7. Stand-in backend for offline web replay

- **Traffic-to-API and state inference**:
  - Read redacted recorded HTTP transactions (refusing any capture with unresolved sensitivity flags) and group requests by HTTP method, origin, and inferred path template, recording exclusions for malformed or unsupported exchanges.
  - Infer initial resource state and stateful create/update/delete behaviors from chronological write-followed-by-read sequences, preserving observed value spellings, status codes, and generated-field shapes.
  - Classify every recorded endpoint in a coverage manifest (`stateful`, `static-replay`, or `unmodeled`) so clean-side tests and reports know exactly what the stand-in backend covers.
- **Local offline server**:
  - Package the inferred contract and initial state into a self-contained stand-in bundle that passes secret redaction and leakage checks before crossing to clean-side verification.
  - Serve the stand-in bundle using Python's standard-library HTTP server on `127.0.0.1:0` (ephemeral loopback port) inside the offline verification sandbox, supporting state reset between scenarios so every scenario replays repeatably with zero external network access.

### 8. Per-unit clean-room wall, parallel roles, and shared clean-side contract

- **Unit-scoped artifacts and concurrency**:
  - Store per-unit artifacts under `C/units/<unit>/`, `D/drafts/<unit>/`, and `K/units/<unit>/` (unit writer report, unit reviewer report, unit verify log, unit fix list, unit GATE 2 verdict) rather than single task-wide files.
  - Upgrade `roles` and `domain` so multiple workers can be active simultaneously on distinct units or distinct observer runs. Each worker's domain snapshot check verifies only its scoped write set (plus shared controller metadata), raising a unit-scoped incident on out-of-set writes and a task-level incident on cross-side writes.
  - Provide a deterministic `recreate status` / `recreate next` command that reads disk state (GATE 1 selection, unit waves, active workers, unit statuses) and outputs the next runnable actions so multi-session runs resume cleanly.
- **Extended behavior-spec schema and leakage wall**:
  - Add an application-unit variant to the behavior-spec schema (preserving the skill variant unchanged) supporting: `unit` metadata, `behaviors`, `state_model`, `ui_surface`, `test_seams`, `unknowns`, `asset_refs`, `public_contract`, typed `example_payloads`, and `scenarios` (machine-checkable capability assertions with redacted inputs/expected outcomes).
  - Extend the leakage scanner so typed `example_payloads` and `scenarios` are scanned for source identifier fingerprints, sampled token shingles, `C`/`D` paths, and secrets without false positives from prose code-line rules, while keeping strict bans on code fences, diffs, source paths, and leaked identifiers everywhere else.
  - Keep one-way data flow (`C` -> `D` -> `K`, ADR 0185): only `recreate handoff` moves sanitizer-approved, leakage-clean unit specs and scenario vectors into `K` with SHA-256 manifests. Clean-side briefs take no free text and name only `K` paths.
- **Clean-side shared contract**:
  - Before parallel unit writers start, run a clean-side contract step (a clean writer pass reading all handed-off unit specs and the dependency graph in `K`) that produces a shared clean-side architecture/contract document defining the internal app's project layout, module boundaries, shared types, test seams, asset-slot wiring, and build/test commands in fresh internal names.
  - Dispatch parallel unit writers wave by wave in topological order, each reading the shared contract plus its unit's handed-off spec and upstream units' clean interfaces, followed by a fresh reviewer worker per unit.

### 9. Copied-text check and per-unit GATE 2

- **Multi-layer copied-text check**:
  - Extend the overlap engine to check every file produced for a unit against quarantined outside source files and handed-off specs using four complementary measures:
    1. **Multi-language n-gram overlap**: expand code extensions to all indexed languages (JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++, C#, Ruby, PHP, Scala, Lua, Shell, HTML, CSS), keeping 6-word prose windows (ADR 0191), 8-word code windows, and 12-token code windows.
    2. **Identifier-normalized token similarity**: replace non-keyword identifiers with canonical placeholders while keeping language keywords, punctuation, operators, and literal kinds; compute shingle Jaccard similarity per file pair (above a minimum token floor so tiny boilerplate files do not false-positive) and fail above threshold (default 30% code, 20% prose).
    3. **Consecutive identical line runs**: normalize leading/trailing whitespace, ignore blank/brace-only/import lines, and fail on runs of 5 or more consecutive identical non-trivial lines matching an outside source file.
    4. **Data-value runs**: detect copied structured literal runs (arrays, tables, maps of domain constants) in JSON/YAML/TOML and code data literals.
  - Emit failures to `K/units/<unit>/fixes.json` with only clean-side file path, line range, and check kind/rule ID — never source text, source paths, or similarity excerpts.
- **Per-unit GATE 2 and failure isolation**:
  - Evaluate each unit independently on: handoff integrity, reviewer coverage (every capability behavior rule and acceptance test marked `pass`), sandboxed offline verification (running reviewer-recorded test commands and scenario replays — with the stand-in backend for web units — proving capability behavior rather than exact output equality), application security re-sweep, copied-text check, and domain snapshot integrity.
  - Allow up to 3 clean-side fix iterations per failing unit.
  - If a unit still fails GATE 2, mark only that unit `failed` and mark all transitive dependents in the unit dependency graph `blocked` (recording the failed upstream unit ID). All independent units continue normally.

### 10. Destination export and capability comparison

- **Export to a standalone internal git repository**:
  - Refuse export if no unit passed GATE 2 or if the destination path resolves inside `multi-herdr`.
  - Re-verify the SHA-256 of every file belonging to passed units (and shared clean scaffold) against GATE 2 records before writing.
  - Write the verified clean tree to the destination path, initialize a git repository if one does not exist (or commit onto a clean branch if updating an existing internal app), write the internal app's generated capability list (containing all passed capabilities) and the unfulfilled asset manifest, and verify that zero copied third-party assets or third-party licence/notice files exist in the exported tree.
  - Never push or open a remote pull request automatically.
- **Capability comparison command**:
  - Provide `recreate compare <outside-list> <internal-list>` returning deterministic JSON on stdout and a summary on stderr with three groups:
    - `only_outside`: capabilities in the outside list absent from the internal list.
    - `only_inside`: capabilities in the internal list absent from the outside list.
    - `in_both`: capabilities present in both lists, each tagged `unchanged`, `changed`, or `unknown_coverage` by comparing normalized behavior rules and coverage statements.
  - Support matching by stable `capability_id` plus an optional mapping table so internal capabilities keep full independence from outside naming.
  - Support feeding the `only_outside` and `changed` items into an incremental GATE 1 selection packet when the outside project has a new commit.

## Testing Decisions

- **External behavior only**: All tests assert CLI stdout JSON, stderr summaries, exit codes, persisted artifact schemas, filesystem and git repository state, trust-wall/redaction invariants, loopback CDP messages, loopback HTTP replay responses, and Rust roster launch configs — never private helpers or internal implementation details.
- **Hand-written fixtures only**: Every test fixture (multi-file git repositories, JavaScript bundles with module tables and source maps, HAR/network recordings, capability lists, and copied vs clean-rewritten code files) is written by hand and committed as fixture data. No bundler or external build tool runs during tests or fixture generation.
- **Zero third-party programs except Chrome in Chrome-client tests**: No external parser, decompiler, browser wrapper, or package registry runs in any test. Only the dedicated Chrome-client integration tests may attach to or launch Google Chrome (1 shared instance).
- **Repository quality rules**: Zero code comments in test code (ADR 0004), `sys.dont_write_bytecode = True` / `-B` so no bytecode is written into skill folders (ADR 0169), scrubbed environment variables so no API key or fleet variable leaks into test processes (ADR 0186), and every Python test suite registered in `scripts/script-tests.sh`.
- **Modules and scenarios to test**:
  1. **Existing `skill-intake` regression suite**: Run the entire existing `skill-intake` Python test suite (`scripts/skill-intake/tests/`) unchanged to prove zero behavioral regression on skill harvests.
  2. **End-to-end fixture repository pipeline**: Run a hand-written multi-capability fixture git repository through acquire, inventory, coarse import graph, capability list, GATE 1 selection (`build`, `later`, `never`, target language, destination path), per-unit observer/analyst/sanitizer/handoff, shared contract, writer/reviewer/verify, GATE 2, and export to a temp destination git repository. Verify zero source text or `C`/`D` paths exist anywhere in clean-side worker inputs (`K/briefs/`, `K/handoff/`, `K/context.json`, `K/units/*/fixes.json`), only `build` units are exported, and the destination is a valid standalone git repository with its internal capability list and asset manifest.
  3. **Per-unit GATE 2 failure isolation**: Run a multi-unit fixture with an independent unit, a failing unit, and a unit depending on the failing unit; verify the failing unit stops, its dependent is marked `blocked`, the independent unit passes and exports, and the final report names all three outcomes accurately.
  4. **Copied-text check**: Feed hand-written fixtures covering verbatim copies, identifier-renamed copies, 5+ identical line runs, copied JSON/code data tables, and genuine clean-room rewrites across Python, JavaScript, Rust, and Go; verify copied units fail GATE 2 with source-blind fix entries and clean rewrites pass.
  5. **Coarse tokenizer and import graph**: Test hand-written multi-language fixtures including fake imports inside comments/strings, relative paths, and cyclic imports; verify correct dependency edges, wave ordering, and deterministic cycle handling.
  6. **Capability comparison**: Test hand-written pairs of capability lists covering additions, removals, unchanged matches, changed behavior rules, and unknown coverage; verify exact `only_outside`, `only_inside`, and `in_both` outputs.
  7. **Sandboxed runner and secret redaction**: Run 2 parallel fixture workers in separate run directories; verify isolation, timeout process-group teardown, refusal when sandbox is disabled, credential-directory denial, and redaction across plain, URI, JSON, hex, and base64 encodings.
  8. **Stand-in backend offline replay**: Build a stand-in backend from hand-written recorded HTTP read/create/update/delete traffic and replay a scenario against it on loopback with external network disabled; verify stateful responses and unmodeled-endpoint coverage reporting.
  9. **Chrome CDP client (hermetic + real Chrome)**:
     - Hermetic tests against an in-process Python loopback mock CDP server verify WebSocket framing, out-of-order command ID correlation, malformed wire JSON handling, origin allowlisting, URL credential scrubbing, and `disposeOnDetach: true` context lifecycle with 0 Chrome processes.
     - Real-Chrome integration test runs 2 concurrent workers against 1 Chrome instance, opening 2 isolated tabs against distinct local fixture pages (with distinct cookies, `localStorage`, and network calls), and verifies each worker gets a separate recording with zero cross-tab leakage and leaves the shared Chrome running cleanly.
  10. **Roster and catalog security tests**: Extend the Rust `intake_roster` and `skills_catalog` test suites to verify `app-recreator`, `intake-observer`, `skill-importer` (cannot spawn `intake-observer`), the 5 shared `intake-*` personas, and `app-recreate` bundle metadata.
- **Prior art in the codebase**:
  - `scripts/skill-intake/tests/` (`base.py`, `test_cr.py`, `test_verify.py`, `test_roles.py`, `test_scan.py`) for isolated `python3 -I -B` CLI integration tests.
  - `crates/horch-core/tests/intake_roster.rs` and `crates/horch-core/tests/skills_catalog.rs` for Rust persona confinement and bundled-skill invariants.
  - `docs/specs/shared-chrome.md` and `crates/horch/src/cmd/browser.rs` for shared headless Chrome and isolated CDP browser context verification.
  - `scripts/dev/overlap_check.py` and `skills/skill-intake/scripts/intakelib/overlap.py` for overlap verification patterns.

## Out of Scope

- **Terminal programs without source code**: Deferred by the operator to a later wave (target kind 3).
- **Native binaries, managed-code assemblies, Android packages/devices, firmware, and desktop GUI applications**: Excluded because they require decompilers, device bridges, or container/VM runtimes forbidden by the operator's policy.
- **Electron applications, semantic data-flow graphs, and full AST/module graphs**: Deferred to later waves (to be built in-house when prioritized).
- **Exact-output, exact-layout, or exact-pixel equality with the outside app**: Rejected; similarity is measured strictly by capability behavior and passing capability tests.
- **An MCP server, external agent-client registration/setup, standalone release packaging, and third-party disassembler/analysis provider plumbing**: Not needed because the fleet runs through its own CLI and task ledger, and external analysis providers are forbidden.
- **Copying outside media, fonts, audio, or product copy**: Assets are never copied from the outside app; only an asset manifest is emitted for the operator to fulfill.
- **Automatic remote git push or pull request creation for the generated internal app**: Export writes and commits locally in the operator's destination repository only.

## Open Questions

1. **Test seams**: Do these seams match your expectations?
   - **Options**:
     - (A) 2 existing seams (the isolated `python3 -I -B` CLI harness + the Rust `intake_roster`/`skills_catalog` tests) plus 1 narrow new loopback CDP endpoint seam for the Chrome client.
     - (B) Add separate direct Python unit-test seams for every internal submodule (tokenizer, graph, redactor, stand-in backend, overlap engine) in addition to the CLI seam.
   - **Recommendation**: Option (A). Three seams (only one new) keep tests anchored to external CLI, roster, and protocol behavior so internal refactors never break tests, while still letting Chrome-client unit tests run fast and hermetically without launching Chrome.

2. **Proposed names for the new skill, controller persona, and observer persona**:
   - **Options**:
     - (A) Skill `app-recreate`, controller persona `app-recreator`, observer persona `intake-observer`.
     - (B) Skill `recreate`, controller persona `recreator`, observer persona `recreate-observer`.
     - (C) Skill `app-intake`, controller persona `app-importer`, observer persona `intake-observer`.
   - **Recommendation**: Option (A). `app-recreate` / `app-recreator` mirrors `skill-intake` / `skill-importer` under the `<domain>-<role>` roster naming rules while keeping the operator's word "recreate", and `intake-observer` fits the existing `intake-*` hidden role family while `skill-importer` explicitly omits it from `spawn_only`.

3. **How `app-recreate` shares `intakelib` with `skill-intake`**:
   - **Options**:
     - (A) Keep `intakelib` as one canonical package inside `skill-intake` and have `app-recreator` and the role personas carry `[app-recreate, skill-intake]`, matching the existing sibling-skill script pattern (`video-audio` + `video-storyboard`).
     - (B) Introduce a new shared Python library directory outside `skills/` and update `horch`'s Rust skill bundler to bundle it alongside skills.
     - (C) Copy `intakelib` into `app-recreate`.
   - **Recommendation**: Option (A). It avoids code duplication and avoids changes to the Rust skill-bundling build while following an already-established repository convention.

4. **Default thresholds for the copied-text check in GATE 2**:
   - **Options**:
     - (A) 30% identifier-normalized token Jaccard for code files (above a minimum token floor), 20% for prose files, and 5 consecutive normalized identical non-trivial lines, alongside the existing 6-word prose / 8-word code / 12-token code n-gram overlap checks.
     - (B) Stricter defaults (20% code, 15% prose, 4 consecutive lines).
     - (C) Warning-only in version 1 until calibrated on a live recreation run.
   - **Recommendation**: Option (A). These thresholds match the repository's prior application-rebuild similarity gate, catch identifier-renamed copies reliably, and remain overridable when legitimate boilerplate requires adjustment.

5. **Nested OS sandboxing when `intake-observer` executes an outside app on macOS**:
   - **Options**:
     - (A) Let `intake-observer` invoke the sandboxed runner directly, verifying nested macOS `sandbox-exec` behavior in the first implementation ticket, and fall back to controller-brokered execution (`app-recreator` runs the sandboxed outside-app command from the observer's declarative observation plan while keeping its Read-deny on `quarantine/`) if macOS Seatbelt refuses nesting inside a Claude sandboxed pane.
     - (B) Always route outside-app execution through `app-recreator` so `intake-observer` never runs arbitrary outside binaries directly inside its own pane.
   - **Recommendation**: Option (A). Direct execution in `intake-observer` is simplest when nested Seatbelt narrowing succeeds, and defining the controller-brokered fallback upfront avoids a design surprise if macOS blocks nested `sandbox-exec`.

6. **Destination git repository writes under `app-recreator`'s static Claude sandbox**:
   - **Options**:
     - (A) Write directly to the operator-named destination path when it is inside the pane's writable filesystem roots; when the destination lies outside the sandbox's static write list, verify the staged export in `K` and print the exact one-line `recreate export --task <T> --dest <path>` command for the operator to run.
     - (B) Broaden `app-recreator`'s static sandbox `allowWrite` list to permit arbitrary filesystem paths.
   - **Recommendation**: Option (A). It preserves strict static sandbox confinement (matching how `skill-importer` handles standalone installs outside the sandbox) while allowing one-step export whenever the operator picks a writable destination.

7. **Directory for new `app-recreate` Python tests**:
   - **Options**:
     - (A) Place new `app-recreate` Python tests under `tests/skills/app-recreate/` (registered in `scripts/script-tests.sh`), keeping `skill-intake`'s existing tests untouched in `scripts/skill-intake/tests/`.
     - (B) Place all new tests inside `scripts/skill-intake/tests/`.
   - **Recommendation**: Option (A). It aligns with root `AGENTS.md` (which designates `tests/skills/` for bundled skill script tests), keeps `skill-intake`'s existing suite cleanly separated as an independent regression seam, and runs both suites in CI and the gate.

## Further Notes

### Glossary updates for a ticket to add to `GLOSSARY.md`

Add a new section for application recreation terms (noting that `unit` here refers to 1 capability inside a recreation run, distinct from a task-ledger `task`):

- **Capability**: 1 thing an application does for its end user, with a behavior rule and a test.
- **Capability list**: All capabilities the tool found in 1 application, with their dependencies, asset slots, and coverage unknowns.
- **Capability comparison**: The report of the difference between 2 capability lists (`only-outside`, `only-inside`, `in-both`).
- **Outside app**: The third-party git repository or web application that the tool reads and observes.
- **Internal app**: The clean-room rebuild in its own git repository that the operator owns and that never depends on the outside app.
- **Observer**: The contaminated-side clean-room role (`intake-observer`) that runs the outside app in a sandbox or Chrome tab and drafts repeatable scenarios.
- **Scenario**: A recorded, redacted series of inputs and observable results for 1 capability.
- **Stand-in backend**: A local offline HTTP server generated from recorded traffic so web scenarios replay without the outside server.
- **Unit**: 1 selected capability as a piece of recreation work with its own per-unit record across `C`, `D`, and `K`.

### ADR candidates for a ticket to write in `docs/adr/` (with index entries in `docs/adr/README.md`)

1. Similarity in application recreation is measured by capability, not by exact output.
2. No third-party parser library; the recreation tool builds its own coarse import graph from its own standard-library tokenizer.
3. Google Chrome is the only permitted third-party program, run as 1 shared instance with 1 isolated browser context and tab per worker through our own CDP client.
4. Application recreation is a second bundled skill (`app-recreate`) on the shared intake library, not an expansion of `skill-intake`.
5. Per-unit GATE 2 failure stops only the failed unit and blocks its transitive dependents while independent units continue.
6. The copied-text gate combines multi-language n-gram overlap, identifier-normalized token similarity, consecutive identical line runs, and data-value runs.

### Existing repository infrastructure and follow-up documentation touches

- **Shared Chrome reuse**: `horch browser` (`docs/specs/shared-chrome.md`) already manages one shared headless Chrome per fleet with `MacAppCodeSignClone` disabled (ADR 0005), bounded starts/stops (ADR 0194), an idle-stop supervisor, and per-client `Target.createBrowserContext({ disposeOnDetach: true })` isolation. The `app-recreate` Python CDP client should connect to `horch browser endpoint` by default rather than introducing a competing Chrome process manager.
- **Existing skill-intake test suite location**: The existing Python tests for `skill-intake` currently reside under `scripts/skill-intake/tests/` (executed by `scripts/script-tests.sh`), while `tests/skills/` currently holds `design-system` tests. Tickets should preserve `scripts/skill-intake/tests/` as the untouched regression seam for `skill-intake`.
- **Supporting repo updates during implementation**: Adding `app-recreate`, `app-recreator`, and `intake-observer` will also require updating `docs/specs/external-imports.md`, `skills/copied.json`, `skills/README.md`, `teammates/README.md`, `scripts/script-tests.sh`, the Rust `skills_catalog` and `intake_roster` tests, and `CHANGELOG.md`.
