# 24: Merge origin/main into the run branch and resolve the 5 conflicts

<!-- horch-ticket: 1 -->
**Persona:** primary `opus-hardening`, fallback `opus` · **Parallel:** no
**Kind:** quality
**Review:** none
**Check:** `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate && HORCH_TEAMMATES_DIR=teammates cargo run --quiet --bin horch -- teammates --check && for i in 1 2 3; do cargo test -p ui-prop-tester --test browser_driver || exit 1; done`
**Own:** `CHANGELOG.md`, `crates/`, `skills/orchestrate/`, `skills/copied.json`, `skills/README.md`, `teammates/`, `docs/skills-and-teams.md`
**Do not touch:** `skills/schema-design-relational/`, `skills/schema-design-nosql/`, `skills/schema-design-graph/`, `docs/research/`

## Goal

The run branch `fleet/schema-design-research` contains `origin/main` (commit cfce3070 or newer), with no conflict and a green gate.

## Context

The run branch started from main at ca11987e. `origin/main` is now 10 commits ahead (releases v0.5.4 to v0.5.8).
Pull requests #475 and #476 on main gave each fleet 1 shared headless Chrome and reworked `crates/ui-prop-tester/`. They added `tests/browser_endpoint.rs`, `tests/browser_semaphore.rs` and `tests/browser_settle.rs`, and changed `tests/support/mod.rs` by 339 lines.
Main also holds tickets with the names `shared-chrome/18-late-exception-root-cause.md` and `external-imports/54-flaky-tests.md`. Main can already fix the same tests that this run fixed.

A test merge shows 5 conflicts:
- `CHANGELOG.md`
- `crates/horch/tests/oracles/skills/skills-json.txt`
- `crates/ui-prop-tester/tests/browser_driver.rs`
- `crates/ui-prop-tester/tests/support/mod.rs`
- `skills/orchestrate/SKILL.md`

The run made these changes that touch them:
- T-18 (commits 5f026ba0, 249937eb): 3 skills registered, teammate `database-dojo`, 1 line in `skills/orchestrate/SKILL.md` section 3 ("Before a new or reshaped data model, schema, save format or persistence layer (software or games), spawn `database-dojo`."), rewording of that file to stay at or under 12288 bytes, test counts and oracles.
- T-21 (commit 7fbf238b): `crates/ui-prop-tester/src/browser/actions.rs` scrolls with `Input.synthesizeScrollGesture`; 4 tests wait for a page condition instead of a fixed timer; `tests/support/mod.rs` limits the binary to 3 Chrome tests at 1 time and owns the Chrome child before it can panic.
- T-23 (the commit after 7fbf238b on the run branch): 1 more fixed wait removed from `browser_driver.rs`.

## Rules for the resolution

- WARNING: Run at most 1 `browser_driver` test binary at 1 time. Start no load loops. The machine is shared.
- Main wins on structure. Keep the shared Chrome design of main in `crates/ui-prop-tester/`.
- For each T-21 and T-23 change in `crates/ui-prop-tester/`, decide 1 of 3: main already fixes the same cause (drop the run's change); main does not fix it (apply the run's fix on top of main's code); main makes it unnecessary (drop it, and say why).
- Do not keep 2 mechanisms for 1 job. If main limits the Chrome count, drop the limit of T-21.
- A retry, a longer sleep, a larger timeout or `#[ignore]` is not a fix.
- `CHANGELOG.md`: keep each line of main. Put the run's line under the unreleased heading.
- `skills/orchestrate/SKILL.md`: take main's text. Add the `database-dojo` sentence again. Keep the file at or under 12288 bytes.
- Oracles and counts: do not merge them by hand. Regenerate them with the method the tests document, then read the diff.
- Counts of Claude workers and teammates in tests: main can have new teammates. Set each count to the real value.

## Steps

1. Run `git fetch origin`. Run `git merge origin/main` in your worktree.
2. Resolve each conflict by the rules above. Write a progress note for each `crates/ui-prop-tester/` decision.
3. Run `cargo build --workspace`. Fix each error.
4. Regenerate the oracles. Read their diff.
5. Run the Check command. Fix each failure at its cause.
6. Commit the merge.

## Out of scope

- Do not rebase the run branch. Do not force-push.
- Do not change the 3 skill folders or `docs/research/`.
- Do not release. Do not change the version.

## Done when

- `git merge-base --is-ancestor origin/main HEAD` exits 0.
- The Check command passes.
- The DONE message lists, for each T-21 and T-23 change, the decision (dropped, kept, adapted) and its reason.
