---
name: validate-teammate
description: Use when the operator types /validate-teammate <name>, asks to add, change or check a teammate in teammates/, or at the end of a session that created or edited one. Runs every horch check and search for the teammate and ends with a short report of what to fix. Make sure to use it after any edit to teammates/<name>.md, even if the operator does not ask for a validation.
---

# Validate a teammate

Run every horch check and search for one teammate in `teammates/<name>.md`,
then report what to fix. This skill is for an operator session opened in this
repository. Fleet workers do not load it.

The skill holds no rule of its own. Every pass or fail comes from a horch
command or a test. The skill does not write or scaffold the teammate: the
recipes [add-teammate](../../../docs/recipes/add-teammate.md) and
[add-skill-graph](../../../docs/recipes/add-skill-graph.md) do that.

## Before you start

- `<name>` is the file name under `teammates/`, without `.md`. Ask the
  operator when it is not clear.
- Run from the repository root or the worktree that holds the teammate.
- A horch built from this checkout is `./target/debug/horch`. Set
  `HORCH_LEDGER_DB` to a scratch file before you run it, for example
  `export HORCH_LEDGER_DB=/tmp/validate-teammate.sqlite3`. A development build
  can migrate the shared task ledger, and the installed horch then refuses it.
- Use `./target/debug/horch` for every step. The installed horch does not hold
  the checks of a teammate that is not merged yet.
- Run `unset HORCH_TEAMMATES_DIR` first. In a fleet pane it points at another
  checkout, and the roster checks then read that checkout.
- Run step 1 again after every edit of `teammates/` or `skills/`. The binary
  holds a copy of both folders.

## Steps

Run the steps in order. Do not stop at the first failure: run all 7, so the
report lists every fix at once.

1. **Build.** `cargo build --workspace --bins`. A change in `teammates/` is
   compiled into the binary, so every later step needs this build.
2. **Roster check.** `./target/debug/horch teammates --check`. It validates
   every teammate and fails on a wrong field.
3. **Matrix row.** `./target/debug/horch teammates --matrix`. Find the row of
   `<name>`. It must show the harness, model, effort, phase, expected skills
   and price that the file declares. Report a price of `unknown`, and an
   effort that is not explicit.
4. **Skill links.** `./target/debug/horch skills graph check --teammate <name>`.
   It requires `skill_links` for each skill this teammate activates, and
   checks only this teammate.
5. **Gaps.** `./target/debug/horch skills graph gaps --json`. `gaps` has a
   `--skill` filter and no teammate filter. Keep only the rows that name
   `<name>`, and report each one.
6. **Orchestrator search.** Read `brief_description` in `teammates/<name>.md`.
   Run `./target/debug/horch teammates search "<brief_description>"`. Then
   take 1 ticket title that the operator gives, or propose 1 that fits the
   teammate and ask the operator to confirm it, and run the same command with
   that title. Record the rank of `<name>` in each result and the group it is
   in: eligible, related or fallback.
7. **Tests.** Confirm the filters with
   `cargo test -p horch-core --test all -- roster:: skill_graph:: --list`.
   Then run `cargo test -p horch-core --test all -- roster:: skill_graph::`.

## The report

End with this report. Write 1 line per check. Do not paste command output.

```
validate-teammate <name>
1 build            pass | fail
2 roster check     pass | fail
3 matrix row       present | missing; price <known | unknown>; effort <explicit | inherited>
4 skill links      pass | warn | fail
5 gaps             none | <n> rows
6 orchestrator     brief_description -> rank <n> (<group>); "<ticket title>" -> rank <n> (<group>)
7 tests            pass | fail
Fix:
- <check number>: <what failed, and the change that fixes it>
```

- A rank of `none` for `<name>` is a fail.
- For step 2, report only the lines that name `<name>` as a failure of the
  teammate. Report any other line as a roster problem outside the teammate.
- For each failure, propose 1 fix. A missing `skill_links` entry or a narrower
  `brief_description` are common ones: name the teammates that outrank
  `<name>` and say what the text lacks.
- Edit a file only when the operator agrees to the fix.
- Report a failure that is not in the teammate, for example a flaky test under
  machine load, as a separate line. Do not hide it.
