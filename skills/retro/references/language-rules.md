# Test the language rules

`R` is the absolute path of `ai_docs/reflections/<slug>`. `<base>` and
`<head>` are `base_branch` and `run_branch` of the run in
`horch ledger run list --json`.

## Steps

1. **List the rules and the changed files.** Run `horch rules list --json` and
   `git diff --name-only <base>...<head>`. When a branch is gone, or the diff
   of a merged run is empty, find the commit `M` that landed the run with
   `git log`. Then `<base>` is `M^1`, `<head>` is `M`, and each `evaluate`
   below also gets `--base M^1 --head M`. When the list is `[]` and the run
   changed no code, write `Language rules: none` and go to section 2 of
   `SKILL.md`. When the list is not `[]` and the run changed no code, skip
   step 2 and step 5.
   Check: both commands exit 0.
2. **Analyse the changed code.** Load the skill `humanize-code`. Run the
   `doctor` of each lane that has one first. Then run its step "Analyse" for
   each changed file that still exists, with 1 output file for each file and
   lane in `R`. Run at most 8 files at the same time. Skip its edits. The lanes
   read the working tree, so it must be at `<head>`. If it is not, run
   `horch ledger worktree scratch retro-<slug>`, then
   `git reset --keep <head>` in that worktree. Run the lanes there, then
   run `horch ledger worktree drop retro-<slug> --reason "retro is done"`.
   Give a lane only the files whose language it reads. A lane that exits 3,
   that fails on a file, or that has no file to read is unavailable: name it
   with `--lane-unavailable` (`A`, `S` or `C`). The other lanes run.
   Check: each lane has a candidate file for each file it reads, or it is named
   as unavailable.
3. **Judge.** Run this command. Repeat `--candidates` for each `a`, `sweep2`
   and `c` file, and `--lane-unavailable` for each such lane.

   ```
   horch rules evaluate --run <slug> --candidates <file> --lane-unavailable <lane>
   ```

   For each line with `(needs judgement)`, and for each rule in a language that
   its lane cannot read, read the changed code. For each pair under
   `Read these pairs for a contradiction:`, read both rules
   (`horch rules show <id>`), the project's `AGENTS.md` and the linter config.
   Write `R/judgements.json`, or `{}` when there is nothing to judge:

   ```json
   {"<rule id>": {"result": "found", "verdict": null, "note": "src/a.rs:12 has the bad pattern"}}
   ```

   `result` is `found` or `clean`. `verdict` is `null`, `"archive"` or
   `"remove"`. `note` is 1 line that names a file and a line.
   Check: each rule that needs judgement has an entry.
4. **Apply.** Run the command of step 3 again with
   `--judgements R/judgements.json --apply`.
   Check: `horch rules evaluate --run <slug> --check` exits 0.
5. **Propose.** Write at most 5 lessons to `R/lessons.json`, as the step
   "Teach" of `humanize-code` says. Do not merge. Ids such as `S-001` repeat
   between the files of 1 lane. So copy each candidate that a lesson cites,
   with its `lane`, into `R/taught.json` as `{"candidates": [...]}`. Give each
   copy a new id, such as `S-101`, and cite that id. For a `reword` verdict,
   write the new text under the same lesson id: the rule id without its
   `<language>-` prefix. Then run `lessons.py check --lessons R/lessons.json`
   and:

   ```
   horch rules import-lessons --lessons R/lessons.json --candidates R/taught.json --run <slug> --from retro
   ```

   For a rule of the project store, add `--level project`.
   Check: it prints `proposed <id>` or `skipped <id>: <reason>` for each lesson.
6. **Record.** Run `horch rules pending --run <slug>`. Put its output and 1
   line for each rule into the block `## Language rules` of `retro.md`.
   Check: each rule that step 4 printed has a line.
