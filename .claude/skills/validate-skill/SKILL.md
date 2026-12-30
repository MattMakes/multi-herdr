---
name: validate-skill
description: Use when the operator types /validate-skill <id>, asks to add, change or check a bundled skill in skills/, or at the end of a session that created or edited one. Runs every horch check and search for the skill and ends with a short report of what to fix. Make sure to use it after any edit under skills/<id>/, even if the operator does not ask for a validation.
---

# Validate a bundled skill

Run every horch check and search for one skill in `skills/<id>/`, then report
what to fix. This skill is for an operator session opened in this repository.
Fleet workers do not load it.

The skill holds no rule of its own. Every pass or fail comes from a horch
command or a test. The skill does not write or scaffold the bundled skill: the
recipes [add-skill](../../../docs/recipes/add-skill.md) and
[add-skill-graph](../../../docs/recipes/add-skill-graph.md) do that.

## Before you start

- `<id>` is the folder name under `skills/`. Ask the operator when it is not
  clear.
- Run from the repository root or the worktree that holds the skill.
- A horch built from this checkout is `./target/debug/horch`. Set
  `HORCH_LEDGER_DB` to a scratch file before you run it, for example
  `export HORCH_LEDGER_DB=/tmp/validate-skill.sqlite3`. A development build can
  migrate the shared task ledger, and the installed horch then refuses it.
- Use `./target/debug/horch` for every step. The installed horch does not hold
  the checks of a skill that is not merged yet.
- Run `unset HORCH_TEAMMATES_DIR` first. In a fleet pane it points at another
  checkout, and the roster checks then read that checkout.
- Run step 1 again after every edit of `skills/` or `teammates/`. The binary
  holds a copy of both folders.

## Steps

Run the steps in order. Do not stop at the first failure: run all 9, so the
report lists every fix at once.

1. **Build.** `cargo build --workspace --bins`. A change in `skills/` is
   compiled into the binary, so every later step needs this build.
2. **Catalog entry.** `./target/debug/horch skills show <id>`. It must print
   the id, the description and the digest. A missing entry means the folder or
   its `SKILL.md` front matter is wrong.
3. **Logic graph.** `./target/debug/horch skills graph check --skill <id>`.
   It requires the graph of this skill and checks only it. A stale digest is a
   warning on stderr: report it as a warning.
4. **Roster.** `./target/debug/horch teammates --check`. It fails on a bundled
   skill that no teammate links.
5. **Gaps.** `./target/debug/horch skills graph gaps --skill <id>`. Report
   every row it prints.
6. **Worker search.** Read `skills/<id>/graph/logic.yaml`. For each trigger
   with `depth: 0`, run
   `./target/debug/horch skills search "<phrase>"` and record the rank of
   `<id>`. Then pick 1 teammate that links the skill (`skill_links` in
   `teammates/<name>.md`) and run
   `./target/debug/horch skills search "<phrase>" --persona <name>` for 1
   trigger. Record the rank and the reason of the match.
7. **Orchestrator search.** Run
   `./target/debug/horch teammates search "<phrase>"` with 1 trigger. Record
   the teammates it offers and the skill hits.
8. **Tests.** Confirm the filters with
   `cargo test -p horch-core --test all -- skills_catalog:: skill_graph:: --list`.
   Then run `cargo test -p horch-core --test all -- skills_catalog:: skill_graph::`.
9. **Evaluation record.** `python3 scripts/skill-evals/evals.py check`, then
   `python3 scripts/skill-evals/evals.py trend <id>`. A new skill, or a skill
   whose content changed, must have a record for its current digest. A
   `FAIL skill-evals:` line for `<id>` is a fail: the fix is to evaluate the
   skill and write the record that the line names. Never edit an older record
   to pass. `pending: <id>` is a finding, not a fail: the skill did not change
   and has no record yet. A newest verdict of `regressed` is a finding.

## The report

End with this report. Write 1 line per check. Do not paste command output.

```
validate-skill <id>
1 build            pass | fail
2 catalog entry    pass | fail
3 graph check      pass | warn | fail
4 roster check     pass | fail
5 gaps             none | <n> rows
6 worker search    "<phrase>" -> rank <n>; with --persona <name> -> rank <n>
7 orchestrator     "<phrase>" -> <teammates>; skill hit rank <n>
8 tests            pass | fail
9 evaluation       pass | pending | fail; newest ER-<nnn>, overall <score>, <verdict>
Fix:
- <check number>: <what failed, and the change that fixes it>
```

- A rank is the position of `<id>` in the output. A rank of `none` is a fail.
  A rank above 1 for a depth-0 trigger is a finding: list the skills that
  rank above `<id>` for that phrase.
- For each failure or finding, propose 1 fix. A narrower trigger is a common one: a
  trigger phrase that other skills share ranks `<id>` low, so name the
  skills that outrank it and say what makes the phrase specific.
- Edit a file only when the operator agrees to the fix.
- Report a failure that is not in the skill, for example a flaky test under
  machine load, as a separate line. Do not hide it.
