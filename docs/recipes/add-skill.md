# Recipe: add a bundled skill

## When

You want a new skill to ship inside `horch`, so a worker can load it in any
harness that exposes skills.

## Before you start

- `skills/README.md`: what the bundles are and the "Deliberate adaptations"
  rules.
- [phase-skills.md](../phase-skills.md): how a phase selects skills and how
  each harness sees them.

In the steps, `<id>` is the skill id, for example `ui-taste`.

## Steps

1. Create `skills/<id>/SKILL.md` with YAML frontmatter `name: <id>` and
   `description:` ("Use when ...", at most 300 characters). Put deep material
   in `skills/<id>/references/*.md`. Only `.md` and `.txt` files; `SKILL.md`
   at most 12 KiB; the whole directory at most 160 KiB. Check:
   `skills_bundled_size_budget` and `skills_bundled_text_only` in
   `crates/horch-core/tests/skills_catalog/budget.rs`. A skill that must ship
   scripts gets its own file
   `crates/horch-core/tests/skills_catalog/not_text_only/<id>.txt`: 1 path
   per line, relative to `skills/<id>/`, or `*` for every file. A line that
   covers no file fails. A licence file is added by its exact path to
   `ALLOWED_LICENCE_FILES` in `crates/horch-core/tests/skills_catalog.rs`
   (today only the `elkjs` licence of `ddd-orchestrate`). Ask before you add
   either exemption.
2. Do not register it in Rust. `crates/horch-core/build.rs` embeds every file
   under `skills/` on the next build. Check:
   `cargo build --workspace --bins && ./target/debug/horch skills show <id>`
   prints the id, a `bundled+` version and the description.
3. Declare where the text comes from.
   - **Every file was written here.** Do nothing. A skill with no entry in
     `skills/copied.json` is own text, and it needs no row in
     `skills/README.md` and no line in `REPO_ORIGINAL`.
   - **A file came from elsewhere**, unchanged or edited. Add an entry to
     `skills/copied.json`, in alphabetical order by name: `name`,
     `copied_files` (the copied files, relative to `skills/<id>/`) and
     `verbatim` (`false` unless the directory is an unchanged copy). No test
     can see that a file came from elsewhere: without the entry, horch
     reports the skill as own text. To copy a skill verbatim, see
     [Copy a skill verbatim](#copy-a-skill-verbatim).

   A skill over the size budget in step 1 that is not verbatim states why in
   `"budget_exempt": "<reason>"` in its entry. An own-text skill gets an entry
   with `"copied_files": []` only for this reason. A test fails a reason on a
   skill within the budget. Check:
   `cargo test -p horch-core --lib skills::catalog::` and
   `cargo test -p horch-core --test all skills_origin`. They fail when an
   entry names a skill or a file that does not exist, and when the entry and
   the row of step 4 do not agree.
4. For a skill with copied files, add a row to `skills/README.md`, in the
   table of its subject and in alphabetical order. The second column is the
   kind (see the list at the top of that file). An own-text skill needs no
   row. Check: `cargo test -p horch-core --test all skills_origin`.
5. Attach the skill. Choose 1:
   - By name, to specific teammates: add `<id>` to their `skills:` list.
     This is how the design skills and `orchestrate` attach. `orchestrate`,
     `skill-creator` and `ddd-orchestrate` are orchestrator-only
     (`ORCHESTRATOR_ONLY_SKILLS`): no other teammate may name them. Check:
     `./target/debug/horch teammates --check`.
   - As an offered skill: add `<id>` to a teammate's `available_skills:`.
     It is in the bundle, and the worker loads it only when a step needs it.
     A book skill attaches only this way (see [Code rules, book skills and workflows](#code-rules-book-skills-and-workflows)).
   - To a phase, for every teammate in that phase: add `<id>` to
     `phase_skills` in `crates/horch-core/src/skills/selection.rs`, and
     update the table in `docs/phase-skills.md`. Check:
     `./target/debug/horch skills --phase <phase> --json` lists it.
6. Write the logic graph `skills/<id>/graph/logic.yaml`, and link the skill
   to at least 1 teammate (step 5). Follow
   [add-skill-graph.md](add-skill-graph.md). Check:
   `./target/debug/horch skills graph check --skill <id>` and
   `./target/debug/horch teammates --check`. The second fails on a skill that
   no built-in teammate links.
7. Evaluate the skill, and write the record to the path that
   `python3 scripts/skill-evals/evals.py next <id>` prints. Do this for a new
   skill and for each change of its content. A change of `graph/` alone needs
   no record. The format is in
   [eval-results/README.md](../../eval-results/README.md). Do this step after
   the last edit of the skill, because the record holds its digest. Check:
   `python3 scripts/skill-evals/evals.py check`. It fails when no record has
   the current digest.
8. Run the gate: `HORCH_REQUIRE_GIT=1 HORCH_REQUIRE_SQLITE=1 just gate`.

## Code rules, book skills and workflows

- **Code rules.** `skills/code-standard/SKILL.md` is the single fleet
  authority for code rules ([ADR 0228](../adr/0228-code-standard-is-the-single-code-authority.md)).
  A skill that touches code names `code-standard` and adds only what is
  specific to its subject. It never restates or contradicts a rule of
  `code-standard`. The project's `AGENTS.md` and linters win over both.
- **Book skills.** A `book-*` skill turns the method
  of 1 book into steps, in our own text
  ([ADR 0226](../adr/0226-book-skills-load-lazily-and-lose-conflicts.md)).
  Its `SKILL.md` states, before the first `##` heading, that `code-standard`
  (or our own skills) and the rules of the project win when the book says
  something else. A teammate names it only in `available_skills`, with an
  informational link, never in `skills` or `skills_when`. No bundled file
  holds a shop, affiliate or referral link. Checks: `fu_c03_*`, `fu_c04_*`
  and `fu_c05_*` in `crates/horch-core/tests/skills_catalog/books.rs`.
- **Workflows.** A skill is a workflow when it ships
  `references/workflow.md`, which starts with `<!-- horch-workflow: 1 -->`
  and holds an intake, a table of phases and 1 brief for each phase
  ([ADR 0227](../adr/0227-workflows-are-marked-by-references-workflow-md.md)).
  Its id starts with `wf-` (`fu_c02_*`). It links to its phase skills only
  with informational links. Check: `./target/debug/horch workflow plan <id>`
  prints the intake and the phases, and `horch skills graph check --skill
  <id>` validates the file.
- **Gating links.** A `skill_links` entry with `class: gating` that is not
  `conflicts_with` adds its target to every bundle that holds the skill, as
  an offered skill, transitively
  ([ADR 0224](../adr/0224-skill-bundles-close-over-explicit-gating-edges.md)).
  Set it only when a step of the skill needs the target.

## The `graph/` folder

`skills/<id>/graph/` is metadata of horch, not text of the skill:

- It is outside the `verbatim: true` file check. A verbatim skill does not
  list `graph/logic.yaml` in `copied_files`.
- Its bytes do not count in the 12 KiB and 160 KiB size budget, and it may be
  a `.yaml` file although the rest of the skill is `.md` and `.txt` only.
- It is outside `content_digest`, the digest that decides if the logic graph
  is stale. Edit the graph alone and it stays fresh; edit `SKILL.md`,
  `references/` or `scripts/` and it is stale (a warning, never a failure).
- It is inside `digest` and inside every materialized skill bundle, so a worker
  reads the step map from its bundle.

## Files this recipe touches

| file | change | required or optional |
|---|---|---|
| `skills/<id>/SKILL.md` | the skill | required |
| `skills/<id>/references/*.md` | deep material | optional |
| `skills/<id>/graph/logic.yaml` | the logic graph | required |
| `eval-results/<id>/spec.yaml` | the compliance spec | required |
| `eval-results/<id>/ER-<nnn>.md` | 1 new evaluation record | required |
| `crates/horch-core/tests/skills_catalog/not_text_only/<id>.txt` | the files that are not `.md` or `.txt` | when the skill ships scripts |
| `skills/copied.json` | 1 entry | when a file came from elsewhere, or for a `budget_exempt` reason |
| `skills/README.md` | 1 row | when a file came from elsewhere |
| `teammates/<name>.md` | `skills:` entry | when attached by name |
| `crates/horch-core/src/skills/selection.rs` | `phase_skills` | when attached to a phase |
| `docs/phase-skills.md` | phase table | when attached to a phase |
| `crates/horch-core/tests/<name>.rs` | the tests of the skill, such as its scripts | optional |
| `crates/horch-core/tests/all.rs` | the `#[path]` and `mod` pair of a new test file | with a new test file |

### 2 tasks that each add a skill

2 tasks that each add an own-text skill and a test file can run at the same
time. The 2 files that they can both change are these:

- `crates/<crate>/tests/all.rs` gets 1 `#[path]` and `mod` pair for each new
  test file. Do not list `all.rs` in the `Own` of the ticket, because 2
  tickets with the same `Own` path run one after the other. Name the line in
  the steps of the ticket, and set `**Worktree:** isolated`: horch refuses a
  commit outside `Own` in a shared worktree, and only reports it in an
  isolated one. Do not add the path later with `horch ledger task-own add`:
  it refuses a path that another task owns, and an owned `all.rs` makes the
  next ticket wait. `.gitattributes` sets `merge=union` for these files, so git
  keeps the pairs of both tasks.
- `teammates/<name>.md`, when both skills go to the same teammate. Give the 2
  tickets an order, or attach the skills in 1 later ticket.

## Copy a skill verbatim

A verbatim skill is an unchanged copy. Use it when a skill is good as it is
(the 30 verbatim `ue-*` skills are an example).

1. Copy the skill directory into `skills/<id>/`. Leave out dotfiles and any
   licence or notice file. The directory name must equal `name:` in
   `SKILL.md`.
2. Add the `copied.json` entry with `"verbatim": true` and every copied file
   in `copied_files`, and the README row of step 4 with the kind `verbatim`.
   Without both, the copy counts as own text. The flag exempts the skill from the 12 KB and 160 KB
   size budget. It does not exempt it from the text-only rule.
3. Check: `cargo test -p horch-core --test all skills_catalog::` and
   `horch skills show <id>` prints `verbatim:     true`.
4. To refresh it, follow "Refresh a copied skill" in
   [skills-and-teams.md](../skills-and-teams.md#refresh-a-copied-skill).

## Tests and oracles

- `crates/horch-core/tests/skills_catalog.rs` checks the catalog against the
  directories, the digests, `copied.json` and the rows of `skills/README.md`.
  `skills_catalog/budget.rs` checks the size budget and the text-only rule.
- Do not add a new skill to `REPO_ORIGINAL` in `skills_catalog.rs`. The list
  stays because the installer of `skill-intake` writes into it.
- `horch skills` and `horch skills --json` oracles
  (`crates/horch/tests/oracles/skills/skills.txt`, `skills-json.txt`) do not
  change for a new skill: `oracle_cli_skills_match` in
  `crates/horch/tests/baseline_cli.rs` compares only the A0 skills. They
  change when you edit an A0 skill (for example `orchestrate` changes
  `skill_file_bytes` in `skills-json.txt`).
- A change to `phase_skills` changes the phase oracles
  `crates/horch/tests/oracles/skills/skills-phase-*.txt` and the per-teammate
  briefings `crates/horch-core/tests/oracles/skills/<teammate>-<phase>.txt`.
- Attaching a skill by name to an A0 teammate changes its oracles
  `crates/horch-core/tests/oracles/skills/<teammate>-*.txt` and
  `crates/horch-core/tests/oracles/launch/<teammate>.json`. Attaching it to a
  teammate with no oracle files changes no oracle.
- Bless only what your plan names, 1 test at a time (`oracle_skills_match`,
  then `oracle_launch_matches`), and check `git status` (see
  [testing-and-gates.md](../testing-and-gates.md#horch_bless)).

## Verification

Type `/validate-skill <id>` in an operator session. It runs the horch checks
and searches for the skill and ends with a short report of what to fix
(`.claude/skills/validate-skill/SKILL.md`).

## Gotchas

- A skill must work in every harness that exposes skills. Say "a browser
  tool, if available", not a tool name of one CLI.
- Never tell the worker to start a subagent or a nested agent CLI.
- `skills/orchestrate/SKILL.md` is a few bytes under its 12 KiB budget. A
  pointer to a new orchestrator skill there needs other text removed.
- Antigravity exposes no skills. A teammate on `antigravity` that names a
  skill is refused at spawn.

## Worked example

`git show --stat e4b0262` (D01) added `ui-taste` and `ui-redesign`: 2 skill
directories and 1 README row each. No Rust file changed. G10 replaced the
skill provenance file with `skills/copied.json`.
