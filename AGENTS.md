<!-- KEYS:begin -->
# KEYS framework

- KEYS is a high-performance AGENTS.md hierarchy installed here
- Agent must follow KEYS instructions across any edits

## Core Contract

- AGENTS.md files are binding work contracts for their subtrees
- Work products, source materials, instructions, records, assets, and durable docs must stay understandable from the nearest applicable AGENTS.md plus every parent AGENTS.md above it
- AGENTS.md is the only agent instruction file in this project. Do not create CLAUDE.md, GEMINI.md, .cursorrules, or other agent instruction files. Put that content in the owning AGENTS.md

## Read Before Editing

1. Read the root AGENTS.md
2. Identify every file or folder you expect to touch
3. Walk from the repository root to each target path
4. Read every AGENTS.md found along each route
5. If a parent AGENTS.md lists a child AGENTS.md whose scope contains the path, read that child and continue from there
6. Use the nearest AGENTS.md as the local contract and parent docs for repo-wide rules
7. If docs conflict, the closer doc controls local work details, but no child doc may weaken KEYS

Do not rely on memory. Re-read the applicable KEYS chain in the current session before editing.

## Update After Editing

Every meaningful change requires a KEYS pass before the task is done.

Update the closest owning AGENTS.md when a change affects:

- purpose, scope, ownership, or responsibilities
- durable structure, contracts, workflows, or operating rules
- required inputs, outputs, permissions, constraints, side effects, or artifacts
- user preferences about behavior, communication, process, organization, or quality
- AGENTS.md creation, deletion, move, rename, or index contents

Update parent docs when parent-level structure, ownership, workflow, or child index changes. Update child docs when parent changes alter local rules. Remove stale or contradictory text immediately. Small edits that do not change behavior or contracts may leave docs unchanged, but the KEYS pass still must happen.

## Hierarchy

- Root AGENTS.md is the KEYS rail: project-wide instructions, global preferences, durable workflow rules, and the top-level Child KEYS Index
- Child AGENTS.md files own domain-specific instructions and their own Child KEYS Index
- Each parent explains what its direct children cover and what stays owned by the parent
- The closer a doc is to the work, the more specific and practical it must be
- Every AGENTS.md ends with a Child KEYS Index section. It lists only direct children: AGENTS.md files with no other AGENTS.md between them and this file
- Each index entry is one line: - [<path>/AGENTS.md](<path>/AGENTS.md) — <scope in one sentence>. The path is relative to the folder of the listing AGENTS.md
- A doc with no children writes - None under its Child KEYS Index

## Child Doc Shape

- Create a child AGENTS.md when a folder becomes a durable boundary with its own purpose, rules, responsibilities, workflow, materials, or quality standards
- Work Guidance must reflect the current standards of the project or user instructions; if there are no specific standards or instructions yet, leave it empty
- Verification must reflect an existing check; if no verification framework exists yet, leave it empty and update it when one exists

Default section order:
- Purpose
- Ownership
- Local Contracts
- Work Guidance
- Verification
- Child KEYS Index

## Style

- Keep docs concise, current, and operational
- Document stable contracts, not diary entries
- Put broad rules in parent docs and concrete details in child docs
- Prefer direct bullets with explicit names
- Do not duplicate rules across many files unless each scope needs a local version
- Delete stale notes instead of explaining history
- Trim obvious statements, repeated rules, misplaced detail, and warnings for risks that no longer exist

## Closeout

1. Re-check changed paths against the KEYS chain
2. Update nearest owning docs and any affected parents or children
3. Refresh every affected Child KEYS Index
4. Remove stale or contradictory text
5. Run existing verification when relevant
6. Report any docs intentionally left unchanged and why
<!-- KEYS:end -->

## Purpose

multi-herdr builds `horch`: a CLI that runs a fleet of AI coding agents in Herdr panes. One orchestrator pane spawns worker panes. horch owns the task ledger, messaging, tiling, cost and telemetry. The repository also ships the roster (`teammates/`), the bundled skills (`skills/`), the Herdr installer and `ui-prop-tester`.

## Ownership

The root owns what no child doc covers:

- `Cargo.toml`, `Cargo.lock`, `justfile`: the workspace of 7 crates and its recipes
- `.cargo/mutants.toml`: the files that `cargo mutants` examines
- `.cargo/config.toml`, `.cargo/git-template/`: every process that cargo starts gets `GIT_TEMPLATE_DIR`, so a repository that a test creates holds `maintenance.auto=false`. Without it git repacks in the background and a write of the test fails. `scripts/script-tests.sh` exports the same variable. The template replaces git's own, so it keeps `hooks/` and `info/exclude`
- `teammates/`: 1 file per teammate, plus `_base/`, `_template.md` and `system_prompt/`. Rules: `teammates/README.md`
- `skills/`: 1 folder per bundled skill, plus `copied.json`. Rules: `skills/README.md`
- `workflows/`: 1 folder `wf-<name>/` per workflow (`workflow.yaml` and `guide.md`), plus `_final.yaml`. Rules: `workflows/README.md`. Recipe: `docs/recipes/add-workflow.md`
- `herdr-docs/`: the mirror of the Herdr docs that `crates/herdr-docs-sync` writes: `tui/` (the `herdr` TUI server), `core/` (`herdr-core`) and `app/` (`herdr-app`). Refresh it with `just herdr-docs`
- `eval-results/`: the evaluation records of the skills, `<skill>/ER-<nnn>.md`, and the compliance spec `<skill>/spec.yaml`. Run the evaluation each time a skill is added or its content changes. Never edit or delete an older record. Rules: `eval-results/README.md`
- `tests/skills/`: tests for bundled skill scripts: Python, and the `node --test` suites of the `ddd` CLI in `tests/skills/ddd/`. The `ddd` tests need `node` on `PATH` and must not depend on the path of the temp folder
- `.claude/skills/`: the project skills `/push-pr`, `/release`, `/delete-comment`, `/tune-fleet`, `/validate-teammate`, `/validate-skill` and `/before-after` (measure a finished change with rounds of questions and answers against the state before it)
- `.github/workflows/`: `ci.yml`, `auto-release.yml`, `release.yml`, `release-retry.yml`
- `.github/dependabot.yml`: quarterly update pull requests for the crates, the GitHub actions and the Rust version
- `deny.toml`: the rules of the CI job `deny`. An `ignore` entry states its reason
- `rust-toolchain.toml`: the Rust version of every build. The workflows `ci.yml`, `auto-release.yml` and `release.yml` repeat it as `toolchain:`. Change them together: a step of the CI job `scripts` fails when they differ
- `changelog.d/`: 1 fragment file `<kebab-slug>.md` per operator-visible change. `scripts/release-prepare.sh` joins the fragments into `CHANGELOG.md` at release. Rules: `changelog.d/README.md`
- `README.md` (user guide), `GLOSSARY.md` (terms), `CHANGELOG.md` (release history, written by `scripts/release-prepare.sh`), `ai_docs/` (design notes and reports)

## Local Contracts

### NEVER use ANTHROPIC_API_KEY - EVER

This is an absolute rule from the operator. It has no exceptions.

- Never read, print, set, export, pass or depend on `ANTHROPIC_API_KEY`
- Never write code, config, docs or teammate files that use it
- Every `claude` run uses the operator's claude.ai subscription login
- The operator's shell can have the variable set. Remove it from every `claude` command you run: `env -u ANTHROPIC_API_KEY claude ...`
- If a task seems to need an API key, stop and ask the operator

### Folders that must not hold an AGENTS.md

A file in one of these folders is read by the build or by a test. Put their rules in this doc or in the parent doc named below.

- `teammates/` and its subfolders: `crates/horch-core/build.rs` and the roster loader read every `.md` except `README.md` as a teammate
- `skills/` and every folder under it: the build compiles every file into the binary except dot files and Python caches, and a file inside a skill folder changes that skill's `digest`. `skills/<name>/graph/` is the exception to the rules below it: it is outside `content_digest` (which decides when a logic graph is stale), the `verbatim: true` file check and the size budgets, and the build still compiles it into the binary and every materialized bundle ([ADR 0205](docs/adr/0205-a-skill-keeps-its-logic-graph-in-graph-and-a-teammate-keeps-its-link-conditions-in-front-matter.md))
- `workflows/` and its subfolders: `crates/horch-core/build.rs` compiles the files into the binary
- `crates/horch/src/cmd/`: every entry needs a row in `docs/architecture.md` (`crates/horch-core/tests/architecture_doc.rs`). Its rules are in `crates/horch/AGENTS.md`
- `crates/horch/ui/`: `ui_assets_serve_every_file` fails on any file that is not `index.html`, `.js` or `.css`. Its rules are in `crates/horch/AGENTS.md`
- `crates/horch/review-ui/`: `rev_ui_assets_serve_every_file` fails the same way. Its rules are in `crates/horch/AGENTS.md`
- `herdr-docs/` and every folder under it: `tui/` holds `agents.md`, which is the same name on a case-insensitive disk, and the sync prunes files

### Repository rules

- `teammates/`, `skills/` and `workflows/` are product data that horch ships. They are not instruction files for agents that work in this repository. Adding a file there adds a teammate or a skill to the binary
- Code carries no comments ([ADR 0004](docs/adr/0004-no-comments-in-code.md)). `scripts/comments/comment_lint.py check` fails on a new one. Never raise `scripts/comments/baseline.json` to pass
- Code that nothing uses is deleted, not kept for later ([ADR 0198](docs/adr/0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md)). `scripts/deadcode/dead_lint.py check` fails on it where the compiler does not look: a `pub` item only tests name, an `allow(dead_code)`, a script definition, a fixture, a test file no suite runs. Never add an entry to `scripts/deadcode/keep.json` to pass
- A decision that the code cannot state goes in a new ADR in `docs/adr/`, with a line in `docs/adr/README.md`
- Do not add a crate dependency. `scripts/check-deps.sh` holds the allowed direct dependencies of `horch-core`, `horch` and `horch-marketplace`, and fails when `Cargo.lock` holds a package that no release target builds ([ADR 0293](docs/adr/0293-a-small-need-is-built-here-and-the-lockfile-holds-only-crates-that-a-release-builds.md)). No async runtime. No HTTP crate: a fetch runs the system `curl`
- Never run the gate or a test under `git rebase -x` or from a git hook. Rebase first, then run the gate as its own command
- Never share a Cargo target dir between checkouts or worktrees. A shared one can embed the other checkout's `teammates/` and `skills/` without an error
- `.claude/rules/horch/` in a project is untracked output of horch (the mirror of the language rules, [ADR 0242](docs/adr/0242-claude-reads-language-rules-from-a-mirror-in-the-project-and-every-other-harness-gets-them-as-text.md)), kept out of git by 1 line of `.git/info/exclude`. This repository commits no file there, and `AGENTS.md` stays the only committed instruction file
- Do not edit `herdr-docs/` by hand. `herdr-docs-sync` overwrites pages and prunes pages that its sources no longer list

## Work Guidance

- Start with the contributor handbook `docs/README.md`, then `docs/architecture.md` to find the file for a concern
- Use the recipes in `docs/recipes/` to add a harness, a skill, a teammate, a command or a workflow
- Use the terms of `GLOSSARY.md`, and not the words an entry lists under "Avoid"
- While you work, run only the tests you touch: `cargo test -p <crate> --test all <file>::` in `horch`, `horch-core` and `horch-e2e`, which build their integration tests as 1 target, and `cargo test -p <crate> --test <file>` elsewhere. Run `just gate` once, before you report ready. It runs only the suites that your change can affect
- A test names the file that it reads as 1 string literal, so that `scripts/affected.py` finds the link
- A user-visible change adds 1 fragment file `changelog.d/<kebab-slug>.md`. Never edit `## Unreleased` in `CHANGELOG.md`: `scripts/check-changelog-fragments.sh` fails when it is not empty. `auto-release.yml` runs after `ci.yml` passes on a push to `main` ([ADR 0254](docs/adr/0254-a-release-starts-only-after-ci-passes-on-the-tip-of-main.md)). Use `/push-pr` to open a pull request and `/release` to follow a release
- Set `HORCH_BLESS=1` only when the plan says an oracle changes. The rules are in `crates/horch-core/tests/AGENTS.md`

## Verification

- The gate: `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`. It runs `scripts/phase-gate.sh`, which asks `scripts/affected.py` for the suites that the change can affect, and prints `GATE GREEN`. `just gate --all` runs every suite: use it for a large combined landing ([ADR 0304](docs/adr/0304-a-test-runs-only-when-something-that-it-checks-has-changed.md)). `docs/testing-and-gates.md` explains each step and each failure
- CI (`.github/workflows/ci.yml`) makes the same choice for a pull request. A push to `main` runs every suite, or none when the pull request passed every suite on an equal tree. The suites: the unit and the integration tests of the workspace as 2 parallel jobs on Linux and on macOS, the comment lint, the dead-code check, the check of the evaluation records and `scripts/script-tests.sh` (every test suite that is not Rust; a slow one only when its files change), `cargo doc` with `-D warnings`, `cargo clippy --release` with `-D warnings`, `cargo clippy --all-targets` with `-D warnings` on Linux, a Windows build, and the job `deny` (`cargo deny check advisories sources`)
- Roster: `just teammates-check`
- Mutation tests, outside the gate and CI: `just mutants`. It needs `cargo-mutants`, runs 1 pass per file of `.cargo/mutants.toml` and writes its reports to `target/mutants/`. `docs/specs/mutation-tests.md` section 4 has the limits of the tool

## User Preferences

When the user requests a durable behavior change, record it here or in the relevant child AGENTS.md

### A test runs only when it makes sense

The operator, 2026-12-30: "We should make sure that tests only run locally and in CI when they make sense (we changed something that the test checks)." Do not run the complete gate by habit. Run the tests of what you changed and of its users, 1 time, on the final state

### A check or a doc line describes the project as it is now

A tool check, a constant, a test that pins a list, or a line in a doc says what is true today. It is not an order to keep it true. The operator's request and the contracts in the AGENTS.md chain are the orders.

- The request asks for the change (its primary intent): make the change, and update each check, test and doc that described the old state. Do not narrow the request to fit the old state
- The change would be a side effect that the request did not ask for: stop and ask the operator first. If you cannot tell which case it is, ask
- Nothing in the request touches the fact: keep to it
- First look for a way to do what was asked that leaves the fact as it is
- Never report your own narrowing as a limit. Say "I chose", not "the tool refuses"
- A check that refuses on purpose gives its reason in the message, so that the reader can tell a decision from an accident

## Child KEYS Index

- [crates/horch-core/AGENTS.md](crates/horch-core/AGENTS.md) — The domain: roster, harnesses, routing, executions, messaging, workspace, telemetry and the task ledger.
- [crates/horch/AGENTS.md](crates/horch/AGENTS.md) — The `horch` CLI, the telemetry web server and its page.
- [crates/horch-e2e/AGENTS.md](crates/horch-e2e/AGENTS.md) — Fake harness binaries and the hermetic end-to-end tests.
- [crates/horch-marketplace/AGENTS.md](crates/horch-marketplace/AGENTS.md) — Skill sources, installs and the lockfile.
- [crates/herdr-install/AGENTS.md](crates/herdr-install/AGENTS.md) — The installer of the Herdr CLI.
- [crates/herdr-docs-sync/AGENTS.md](crates/herdr-docs-sync/AGENTS.md) — The mirror of the herdr, herdr-core and herdr-app docs into `herdr-docs/`.
- [crates/ui-prop-tester/AGENTS.md](crates/ui-prop-tester/AGENTS.md) — Property testing for web and terminal UIs.
- [scripts/AGENTS.md](scripts/AGENTS.md) — The gate, its checks, the live checks, and the install and release scripts.
- [docs/AGENTS.md](docs/AGENTS.md) — The contributor handbook, decision records, specs and live-check results.
