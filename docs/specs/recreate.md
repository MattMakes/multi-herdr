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

Add a second bundled skill (**`app-recreate`**) built on the shared intake library (`intakelib`), directed by a new offered controller persona (**`app-recreator`**), and adding one new contaminated-side role persona (**`intake-observer`**) alongside the five existing intake role personas (`intake-auditor`, `intake-analyst`, `intake-sanitizer`, `intake-writer`, `intake-reviewer`). The existing `skill-intake` skill and `skill-importer` persona remain unchanged for safe skill harvests.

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
   - All GATE-2-passed units are exported to the operator's destination folder as a standalone git repository with its own internal capability list and an asset checklist for the operator to supply, with zero copied third-party assets or third-party licence files. When the destination lies inside the pane's writable roots, the tool writes directly; when it lies outside the sandbox's static write list, the tool verifies the staged export in `K` and prints the exact one-line `recreate export` command for the operator to run.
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
52. As an operator, when the outside project gets a new commit, I want to re-run capability extraction and capability comparison against my internal app and mark the new or changed `only-outside` capabilities at the GATE 1 of a new task, so that I can grow my internal app incrementally over time.

### Security, roster, and testability

53. As an orchestrator, I want `app-recreator` to appear in the offered roster with a concise one-line description while `intake-observer` remains hidden (`offered: false`, spawned only by `app-recreator` via `recreate spawn` with `--exact`), so that only the recreation controller can start contaminated observers.
54. As a developer running the repository gate, I want all `app-recreate` tests to use hand-written fixtures (never running external bundlers or build tools to generate fixtures) and to run zero third-party programs except Chrome in the Chrome-client tests, so that the test suite stays hermetic, deterministic, and compliant with the supply-chain policy.
55. As a developer running the Chrome-client tests, I want a real-Chrome test that runs 2 concurrent workers on 2 isolated tabs of 1 Chrome instance and verifies they get separate recordings without leaking storage or closing the browser, so that multi-worker browser isolation is proven end-to-end.

## Test Seams

Every behavior is verified at exactly 3 high-level seams — 2 existing seams reused directly, and 1 narrow new seam strictly for the Chrome DevTools Protocol transport — with no separate direct Python unit-test seams for internal submodules:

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

- **Second skill on the shared library**: Create a new own-text bundled skill **`app-recreate`** with its own CLI entrypoint (`recreate`), role prompts for application recreation, and JSON schemas. Keep `skill-intake` and its `intake` CLI completely unchanged for skill harvests. Keep `intakelib` as one canonical package inside `skill-intake` (no duplication into `app-recreate` and no changes to `horch`'s Rust skill bundler): `app-recreator` and the role personas carry both skills (`[app-recreate, skill-intake]`), matching the repository's existing sibling-skill script pattern (`video-audio` + `video-storyboard`), so the `recreate` launcher resolves `intakelib` beside the sibling skill while setting `sys.dont_write_bytecode = True` (ADR 0169).
- **Persona names** (following the `<domain>-<role>` and `intake-*` roster conventions):
  - **`app-recreator`** (offered everywhere; Claude Opus, high effort; `horch_access: full`; no fallback harness; no subagents; Read denied on quarantine paths; `spawn_only` limited to `intake-auditor`, `intake-observer`, `intake-analyst`, `intake-sanitizer`, `intake-writer`, `intake-reviewer`).
  - **`intake-observer`** (`offered: false`; Claude Opus, medium effort; `horch_access: report`; no fallback harness; no subagents; no web-fetch/web-search/MCP tools; its static sandbox opens the contaminated side root of the `app-recreate` state base for read and write, because a teammate file cannot name a task, and it denies `D`, `K`, the authority root, the operator root and credential directories).
  - **`skill-importer`** keeps its existing role and explicitly lists only the 5 non-observer `intake-*` personas in `spawn_only` so a skill harvest can never spawn `intake-observer`.
  - The 5 existing `intake-*` personas expand their static sandbox allow/deny rules symmetrically to cover both the `skill-intake` state base and the `app-recreate` state base while keeping each side strictly isolated from the other two sides under both bases.
- **Separate state base**: In fleet mode, `app-recreate` uses `~/.local/state/app-recreate/` (with side roots `contaminated/<task>`, `drafts/<task>`, `clean/<task>`, mode `0700`, opaque task IDs carrying no source name). In tests and standalone runs, the base is overridable and is refused inside agent config directories, synced folders, or the current git repository.
- **Authority and operator roots**: Each task also has `authority/<task>` (A, the SHA-256 record of each file that a gate trusts, the role ledger and the clean id map) and `operator/<task>` (O, the GATE 1 decision). No role sandbox opens them. See ADR 0206.
- **Strict repository constraints**: Standard-library Python 3.11+ only for the CLI and library, zero new Rust crate dependencies, zero code comments (ADR 0004), and zero reads, writes, or dependencies on prohibited API key environment variables (ADR 0008).

### 2. External-imports specification update

- Update the external-imports specification to document:
  - Application-code clean-room recreation rules (quarantine, sandboxed observation, capability selection at GATE 1, per-unit clean-room rebuild, copied-text gate, asset non-copying, and export to an external internal git repository).
  - The operator-approved Chrome exception to D1: the operator's already-installed Google Chrome (1 shared instance, 1 isolated tab per worker, driven by our own CDP client) is the only third-party program permitted during web observation and Chrome-client tests.

### 3. Acquisition, inventory, and coarse multi-language import graph

- **Target kinds (version 1)**:
  - `repo`: local directory, git repository URL (supporting any standard git host over HTTPS/SSH allowed by the controller's network policy, cloned shallowly with hooks, symlinks, submodules, and LFS smudge off, removing `.git/` after recording commit identity), or archive (`.zip`, `.tar`, `.tar.gz`, `.tgz` with transactional bounded extraction and path-traversal refusal).
  - `web`: live HTTP/HTTPS origin observed via Chrome (with explicit origin allowlist), made with `recreate acquire <origin> --web --allow-origin <origin>` (ADR 0208), or offline web capture input (saved HAR archive or local bundle folder).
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
  - Remove the 20,000-identifier cap on source fingerprinting. The identifier and shingle sets stop at 2,000,000 and 4,000,000 entries, the file records its coverage, and the wall refuses a handoff when the coverage is not complete.

### 4. Application-code security sweep and GATE 1 contract

- **Application triage profile**:
  - Separate application-code triage rules from skill-harvest triage rules inside `intakelib` so skill harvests remain untouched.
  - Preserve all never-acceptable rules (hidden prompt-injection / invisible / bidi / tag-character smuggling, credential/keychain/full-environment exfiltration, decode-then-run, prohibited API key access, and malicious-intent abort).
  - Treat normal application constructs (network clients, app config environment reads, build scripts, source copyright headers, declared dependencies) as recorded facts and declared capabilities rather than automatic removal or opaque-abort findings.
- **Capability list schema**:
  - Store the outside app's capability list on `C` as schema-validated JSON containing: target metadata (target kind, identity, revision/origin, tree digest, primary language), licence report, asset manifest reference, global coverage unknowns, and an ordered list of capabilities.
  - Each capability carries: stable `capability_id`, `clean_id` (its unit id, ADR 0207), `title`, `summary`, `behaviors` (given/when/then rules), `acceptance_criteria` (capability-level test conditions independent of exact layout/names), `depends_on` (other capability IDs), `evidence_files` (contaminated-only provenance, never handed off), `unknowns`, `asset_slots`, and `decision` (`pending`, `build`, `later`, `never`).
- **GATE 1 operator pause**:
  - Present the capability list, licence summary, asset manifest, security summary, detected primary language, and any dependency cycles to the operator and pause.
  - Accept the operator's GATE 1 decision artifact specifying: `proceed` (`true`/`false`), `target_language` (default: primary language of outside source), `destination_path` (absolute path outside `multi-herdr`), `dependency_policy` (`stdlib-only`, `approved-list`, or `any-vetted` with optional allowed list), and per-capability dispositions (`build`, `later`, `never`).
  - Refuse all clean-room build stages unless `proceed` is `true`, `destination_path` is valid and outside this repository, and at least one capability is marked `build`.
  - Only the operator records the decision, in an own terminal. The ids `scaffold` and `standin` are reserved, so no capability uses them.

### 5. Sandboxed runner and secret redaction

- **Sandboxed outside-app runner**:
  - Extend the existing OS sandbox wrapper (`sandbox-exec` on macOS, `bwrap` on Linux) with an observation-run profile distinct from the clean-side verification profile.
  - Allocate one unique run directory per invocation under `C/runs/<run-id>/` (containing a private working directory, isolated temp dir, stdout/stderr logs, and captured artifacts) so multiple workers can execute the outside app concurrently without colliding.
  - Deny reads of `D`, `K`, other tasks, and host credential directories; deny writes outside the worker's own run directory and `/dev/null`; scrub the launch environment (passing only minimal runtime variables plus a run ID); block external network access by default, permitting loopback (`127.0.0.1`) only when observing a local app server or talking to the local Chrome debugging socket.
  - Launch processes with no shell in a detached process group/session (ADR 0065), enforce wall-clock timeout and output-byte budgets, and guarantee process-group termination (`SIGTERM`, bounded grace wait, then `SIGKILL`) on exit, timeout, or abort. Record exit status, bounded output, and cleanup status separately so primary evidence survives cleanup errors.
  - Refuse execution with a typed exit code whenever no OS sandbox is available on the host.
- **Execution ownership and nested macOS sandbox fallback**:
  - macOS Seatbelt (`sandbox-exec`) does not nest inside a sandboxed pane. So `intake-observer` writes a declarative observation plan, and the operator runs it with `recreate observe-run` in an own terminal. No agent runs it.
- **Secret redaction engine**:
  - Apply deterministic redaction to every observation artifact (terminal output, HTTP requests/responses, URLs, DOM snapshots, storage snapshots, scenario files) before writing scenario artifacts.
  - Match credential headers (`Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie`) case-insensitively, strip URL userinfo credentials, redact common token patterns, and replace any declared secret values across plain, URI-encoded, JSON-escaped, hex, UTF-16, and base64 spellings, merging overlapping spans and suppressing output if a concatenation would reconstruct a declared secret.

### 6. Chrome DevTools Protocol client and web observation

- **Own CDP client**:
  - Implement a standard-library Python CDP client over loopback HTTP (`/json/version`) and RFC 6455 WebSocket framing over standard `socket`.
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
  - Package the inferred contract and initial state into a self-contained stand-in bundle. `standin build` writes it to `D`, a sanitizer checks it as the reserved unit `standin`, and `standin publish` copies it to `K` after secret redaction and leakage checks (ADR 0205).
  - Replay checks each scenario step that maps to an HTTP exchange. A browser step (`navigate`, `click`, `input`, `wait`) without an exchange and a step whose exchange the wall removed are `excluded`. Any other step without a check, such as a DOM `assert`, is `missing`, and a scenario with a missing step is `incomplete`. Each scenario names the units that it proves in `units`: `standin build` sets them from the JSON `name` of the scenario record when that name is a capability id. A sanitizer changes wire data only; `standin publish` refuses a bundle whose units, capture losses, checks or steps differ from the build. GATE 2 replays only the scenarios of the unit, and it does not pass a unit with an `incomplete` scenario or with no scenario. A capture without a scenario record models the backend and proves no unit.
  - `standin build` writes no draft when the leakage scan finds a leak. The rejected bytes stay in `C`.
  - Serve the stand-in bundle using Python's standard-library HTTP server on `127.0.0.1:0` (ephemeral loopback port) inside the offline verification sandbox, supporting state reset between scenarios so every scenario replays repeatably with zero external network access.

### 8. Per-unit clean-room wall, parallel roles, and shared clean-side contract

- **Unit-scoped artifacts and concurrency**:
  - Store per-unit artifacts under `C/units/<unit>/`, `D/drafts/<unit>/`, and `K/units/<unit>/` (unit writer report, unit reviewer report, unit verify log, unit fix list, unit GATE 2 verdict) rather than single task-wide files.
  - Upgrade `roles` and `domain` so multiple workers can be active simultaneously on distinct units or distinct observer runs. Each worker's domain snapshot check verifies only its scoped write set (plus shared controller metadata), raising a unit-scoped incident on out-of-set writes and a task-level incident on cross-side writes.
  - Provide a deterministic `recreate status` / `recreate next` command that reads disk state (GATE 1 selection, unit waves, active workers, unit statuses) and outputs the next runnable actions so multi-session runs resume cleanly.
- **Extended behavior-spec schema and leakage wall**:
  - Add an application-unit variant to the behavior-spec schema (preserving the skill variant unchanged) supporting: `unit` metadata, `behaviors`, `state_model`, `ui_surface`, `test_seams`, `unknowns`, `asset_refs`, `public_contract`, typed `example_payloads`, and `scenarios` (machine-checkable capability assertions with redacted inputs/expected outcomes).
  - Extend the leakage scanner so typed `example_payloads` and `scenarios` are scanned for source identifier fingerprints, sampled token shingles, `C`/`D` paths, and secrets without false positives from prose code-line rules, while keeping strict bans on code fences, diffs, source paths, and leaked identifiers everywhere else.
  - Keep one-way data flow (`C` -> `D` -> `K`, ADR 0185): exactly 2 commands write to `K` from the other sides. `recreate handoff` moves sanitizer-approved, leakage-clean unit specs and scenario vectors with SHA-256 manifests. `recreate standin publish` moves the sanitized stand-in bundle (ADR 0205). Clean-side briefs take no free text and name only `K` paths.
  - A unit id is the clean id of its capability (ADR 0207), so no name of a source folder crosses the wall. Unit `scaffold` is the shared clean base that each other unit depends on.
- **Clean-side shared contract**:
  - Before parallel unit writers start, run a clean-side contract step (a clean writer pass reading all handed-off unit specs and the dependency graph in `K`) that produces a shared clean-side architecture/contract document defining the internal app's project layout, module boundaries, shared types, test seams, asset-slot wiring, and build/test commands in fresh internal names.
  - Dispatch parallel unit writers wave by wave in topological order, each reading the shared contract plus its unit's handed-off spec and upstream units' clean interfaces, followed by a fresh reviewer worker per unit.

### 9. Copied-text check and per-unit GATE 2

- **Multi-layer copied-text check**:
  - Extend the overlap engine to check every file produced for a unit against quarantined outside source files and handed-off specs using four complementary measures:
    1. **Multi-language n-gram overlap**: expand code extensions to all indexed languages (JavaScript, TypeScript, Python, Rust, Go, Java, Kotlin, Swift, C, C++, C#, Ruby, PHP, Scala, Lua, Shell, HTML, CSS), keeping 6-word prose windows (ADR 0191), 8-word code windows, and 12-token code windows.
    2. **Identifier-normalized token similarity**: replace non-keyword identifiers with canonical placeholders while keeping language keywords, punctuation, operators, and literal kinds; compute shingle Jaccard similarity per file pair (above a minimum token floor so tiny boilerplate files do not false-positive) and fail above threshold (default 30% code, 20% prose).
    3. **Consecutive identical line runs**: normalize leading/trailing whitespace, ignore blank/brace-only/import lines, and fail on runs of consecutive identical non-trivial lines reaching the configured limit (default 5) matching an outside source file.
    4. **Data-value runs**: detect copied structured literal runs (arrays, tables, maps of domain constants) in JSON/YAML/TOML and code data literals.
  - **Configurable thresholds**: Default thresholds are 30% identifier-normalized token Jaccard for code files (above a minimum token floor), 20% for prose files, and 5 consecutive normalized identical non-trivial lines, alongside the 6-word prose / 8-word code / 12-token code n-gram overlap checks. All copied-text thresholds remain configurable so legitimate boilerplate can be adjusted without changing code.
  - Emit failures to `K/units/<unit>/fixes.json` with only clean-side file path, line range, and check kind/rule ID — never source text, source paths, or similarity excerpts.
- **Per-unit GATE 2 and failure isolation**:
  - Evaluate each unit independently on: handoff integrity, reviewer coverage (every capability behavior rule and acceptance test marked `pass`), sandboxed offline verification (running reviewer-recorded test commands and scenario replays — with the stand-in backend for web units — proving capability behavior rather than exact output equality), application security re-sweep, copied-text check, and domain snapshot integrity.
  - A stand-in scenario with missing coverage has the status `incomplete`. It is not a pass, and the verify record and the report name its missing steps. An incomplete scenario of 1 unit does not change the result of another unit.
  - The test commands report 1 result line for each behavior and scenario id through the file that `RECREATE_RESULTS` names. A missing id, an unknown id or a `fail` fails the unit.
  - Allow up to 3 clean-side fix iterations per failing unit.
  - If a unit still fails GATE 2, mark only that unit `failed` and mark all transitive dependents in the unit dependency graph `blocked` (recording the failed upstream unit ID). All independent units continue normally.

### 10. Destination export and capability comparison

- **Export to a standalone internal git repository**:
  - Refuse export if no unit passed GATE 2 or if the destination path resolves inside `multi-herdr`.
  - Re-verify the SHA-256 of every file belonging to passed units (and shared clean scaffold) against GATE 2 records before writing.
  - Write the verified clean tree to the destination path, initialize a git repository if one does not exist (or commit onto a clean branch if updating an existing internal app), write the internal app's generated capability list (containing all passed capabilities) and the unfulfilled asset manifest, and verify that zero copied third-party assets or third-party licence/notice files exist in the exported tree.
  - **Static sandbox handling for destination writes**: Keep `app-recreator`'s static Claude sandbox write rules narrow rather than permitting arbitrary filesystem paths. When the operator's destination path lies inside the pane's writable filesystem roots, write directly to the destination and commit. When the destination path lies outside the sandbox's static write list, verify the staged export in `K` and print the exact one-line `recreate export --task <T> --dest <path>` command for the operator to run.
  - Never push or open a remote pull request automatically.
- **Capability comparison command**:
  - Provide `recreate compare <outside-list> <internal-list>` returning deterministic JSON on stdout and a summary on stderr with three groups:
    - `only_outside`: capabilities in the outside list absent from the internal list.
    - `only_inside`: capabilities in the internal list absent from the outside list.
    - `in_both`: capabilities present in both lists, each tagged `unchanged`, `changed`, or `unknown_coverage` by comparing normalized behavior rules and coverage statements.
  - Support matching by stable `capability_id` plus an optional mapping table so internal capabilities keep full independence from outside naming.
  - Write no selection file (ADR 0209). The summary names the `only_outside` capabilities, and the operator marks them at the GATE 1 of a new task.

### 11. Analysis commands

Each command reads material on `C` and writes 1 record on `C`, with its record in `A`. No gate reads these records, and nothing of them crosses the wall. `recreate next` lists the commands that are due in `analysis`; each entry is optional. The reference of each command is `skills/app-recreate/references/gap-<name>.md`.

- **Inputs**:
  - `unpack`: lists nested packages (zip, jar, wheel, tar, gzip, asar) with a SHA-256 for each member, and extracts them on request.
  - `apk`: reads Android packages: manifest, DEX classes and method references, resources, certificate digests, Flutter files.
  - `apple-bundle`: reads `.app` and `.ipa` bundles: property lists, strings, interface files, Mach-O linked libraries and Objective-C names.
  - `electron`: reads an Electron app: archive, `package.json`, main entry, preloads, pages, IPC channels, fuses.
  - `dotnet`: reads the metadata and the CIL call targets of managed .NET assemblies.
  - `binary`: reads ELF, Mach-O and PE files: sections, symbols, linked libraries, imports, exports, strings, build notes.
  - `web-import`: imports mitmproxy, Fiddler SAZ and HTTP/3 qlog captures, and decodes protobuf, gRPC and gRPC-web bodies.
- **Understanding the app**:
  - `flow`: the static data flow, calls, returns and closures of JavaScript files, and the dynamic forms it cannot follow.
  - `app-graph`: the semantic graph of a JavaScript or TypeScript app: modules, packages, entries, chunks, processes, IPC channels, native bindings.
  - `trace`: follows 1 literal seed through the application graph, and can write a split edit for `curate`.
  - `routes`: the route patterns that the code suggests, with capability proposals for `curate`.
  - `contracts`: the operations of OpenAPI 3.x JSON and GraphQL SDL files, with rule proposals for `curate`.
  - `endpoints`: the HTTP call sites of the code, paired with the recorded requests.
  - `unbundle`: splits a minified JavaScript bundle into module files with byte-range provenance.
  - `compare-bundle`: which source files the captured web app ships, and which shipped code has no source.
  - `compare-versions`: compares 2 acquired revisions of the outside app by inventory, import graph, captures and records.
  - `runtime-reconcile`: matches the known scripts and modules with the captures and runs, and marks dead-code candidates.
- **Recording and replay**:
  - `web-record`: records a web app while the operator works in 1 isolated tab.
  - `web-listeners`: the event listeners of 1 element and the functions that 1 click runs.
  - `observe-compare`: compares 2 sandboxed runs: exit status, normalized output, file effects. `observe-run` records `effects`.
  - `scenario-compare`: compares a run of 1 web scenario on the outside app with a run on the internal app, step by step.
  - `standin-probe`: measures the stand-in against probe recordings of the live app that did not build it.
  - `web scenario` has the steps `request`, `save` and `a11y`. `standin build` lists each write that it does not model in `coverage.withheld`, with a reason and a hint, next to the 3 modes.
- **Evidence and trust**:
  - `evidence`: checks the basis (observed, derived, inferred, unknown) and the evidence ids of each behavior.
  - `obligations`: derives the required claims from the evidence, and shows which unit owns and closes each one.
  - `unknowns`: keeps the residual unknowns as records with revisions, and closes one only with trusted evidence.
  - `readiness`: runs the analysis steps 2 times on each journey and checks that a changed or stale record is refused.
  - `triage` gives each finding a path class. A malicious finding in a test, fixture or tooling file does not abort the triage: GATE 1 holds it as a high finding, and the operator acknowledges it by its id in `acknowledged_findings`. A malicious finding in product, docs or unknown code still aborts with exit 4.
- **Not done**:
  - Role read access to the new records: the C-side role read lists do not hold `C/unpack.json`, `C/quarantine/unpack/`, `C/apk.json`, `C/apple-bundle.json`, `C/electron.json`, `C/dotnet.json`, `C/binary.json`, `C/flow.json`, `C/app-graph.json`, `C/trace.json`, `C/routes.json`, `C/contracts.json`, `C/endpoints.json`, `C/unbundle/`, `C/compare-bundle.json`, `C/compare-versions.json`, `C/runtime-reconcile.json`, `C/observe-compare/`, `C/scenario-compare/`, `C/standin/probe.json`, `C/evidence.json`, `C/obligations.json` and `C/unknowns.json`. These records are tools of the operator and the controller. Records under `C/runs/` and `C/sweep/` are readable.
  - No gate reads an analysis record: GATE 2 does not read `scenario-compare` or `standin-probe` records, and `standin replay` has no page check.
  - The leakage wall holds no identifier of the `apk`, `apple-bundle` or `electron` records.
  - No decompiler: `binary`, `dotnet`, `apk` and `apple-bundle` give no pseudocode, no disassembly and no method bodies. Names are not demangled.
  - `contracts` reads no Swagger 2.0, no OpenAPI YAML and no external `$ref`. `routes` and `endpoints` read literals only and join no mounted router prefix. `flow` reads no TypeScript or JSX, and follows no member call and no call across files.
  - `unbundle` restores no name and splits no scope-hoisted bundle without markers. `compare-bundle` maps no source-map position.
  - `observe-compare` sees no changed or removed file and no process on Linux. `standin-probe` compares a numeric clock by value.
  - `web-import` decodes no `br` or `zstd` body and no HAR input, and its capture `source` stays `har`. `web-record` records no operator key. `web-listeners` lists no ancestor listener.
  - `evidence`: no step writes `behavior_evidence` into the capability list. `obligations` and `unknowns` check ids and digests, not meaning.
  - `status` and `next` read the records of a task without `authority.check`.

## Testing Decisions

- **External behavior only at the 3 defined seams**: All tests run through the 3 defined seams (isolated `python3 -I -B` CLI harness, Rust `intake_roster`/`skills_catalog` tests, and loopback CDP debugger endpoint) and assert CLI stdout JSON, stderr summaries, exit codes, persisted artifact schemas, filesystem and git repository state, trust-wall/redaction invariants, loopback CDP messages, loopback HTTP replay responses, and Rust roster launch configs — never private helpers, internal submodules, or implementation details.
- **Test directory layout**: Place all new `app-recreate` Python tests and their hand-written fixtures under `tests/skills/app-recreate/` and register the suite in `scripts/script-tests.sh`. Keep `skill-intake`'s existing Python tests untouched in `scripts/skill-intake/tests/` as an independent regression seam.
- **Hand-written fixtures only**: Every test fixture (multi-file git repositories, JavaScript bundles with module tables and source maps, HAR/network recordings, capability lists, and copied vs clean-rewritten code files) is written by hand and committed as fixture data. No bundler or external build tool runs during tests or fixture generation.
- **Zero third-party programs except Chrome in Chrome-client tests**: No external parser, decompiler, browser wrapper, or package registry runs in any test. Only the dedicated Chrome-client integration tests may attach to or launch Google Chrome (1 shared instance).
- **Repository quality rules**: Zero code comments in test code (ADR 0004), `sys.dont_write_bytecode = True` / `-B` so no bytecode is written into skill folders (ADR 0169), scrubbed environment variables so no API key or fleet variable leaks into test processes (ADR 0186), and every Python test suite registered in `scripts/script-tests.sh`.
- **Modules and scenarios to test**:
  1. **Existing `skill-intake` regression suite**: Run the entire existing `skill-intake` Python test suite (`scripts/skill-intake/tests/`) unchanged to prove zero behavioral regression on skill harvests.
  2. **End-to-end fixture repository pipeline**: Run a hand-written multi-capability fixture git repository through acquire, inventory, coarse import graph, capability list, GATE 1 selection (`build`, `later`, `never`, target language, destination path), per-unit observer/analyst/sanitizer/handoff, shared contract, writer/reviewer/verify, GATE 2, and export to a temp destination git repository. Verify zero source text or `C`/`D` paths exist anywhere in clean-side worker inputs (`K/briefs/`, `K/handoff/`, `K/context.json`, `K/units/*/fixes.json`), only `build` units are exported, the destination is a valid standalone git repository with its internal capability list and asset manifest, and a non-writable destination path verifies the staged export in `K` and prints the exact `recreate export --task <T> --dest <path>` command.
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
- **Rebuilding native binaries, managed-code assemblies, Android packages/devices, firmware, and desktop GUI applications**: Excluded because they require decompilers, device bridges, or container/VM runtimes forbidden by the operator's policy. The static readers of section 11 only read these formats.
- **Full AST/module graphs**: Deferred. `flow` and `app-graph` of section 11 give a static JavaScript data flow and module graph.
- **Exact-output, exact-layout, or exact-pixel equality with the outside app**: Rejected; similarity is measured strictly by capability behavior and passing capability tests.
- **An MCP server, external agent-client registration/setup, standalone release packaging, and third-party disassembler/analysis provider plumbing**: Not needed because the fleet runs through its own CLI and task ledger, and external analysis providers are forbidden.
- **Copying outside media, fonts, audio, or product copy**: Assets are never copied from the outside app; only an asset manifest is emitted for the operator to fulfill.
- **Automatic remote git push or pull request creation for the generated internal app**: Export writes and commits locally in the operator's destination repository only.

## Open Questions

None.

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
