---
name: ship-run
description: "Use when a fleet run is settled, or the operator says push up a PR, update the PR description, ship the run, wrap up the run, or where is the result: gates and pushes the run branch (LFS too), writes the PR body, and lists the PR URL, run command, file paths and open questions."
---

# Ship Run: the end of a fleet run

`<skill-dir>` is the directory where this SKILL.md sits. The orchestrator runs
these steps in order from the project root. Each step has a check. If a check
fails, stop and report the failed step with its output.

This skill ends at the open PR. The operator merges the PR. Never merge it.

## Inputs

- Argument `<base>` (optional): the base branch of the PR. Without it, use
  `run.base_branch` from `horch ledger status --json`.
- Argument `<run>` (optional): pass it as `--run <run>` to each
  `horch ledger` command and to the script when the project has more than 1
  active run.
- `<branch>`, `<remote>` and the PR URL: `run.run_branch`, `run.remote` and
  `run.pr_url` from the same JSON. When `run.remote` is null, do only steps 1,
  2, 7 and 8. Report that the run has no remote.

When the operator asks only "update the PR description", do steps 5 and 6 on
the open PR.
When the operator asks only "where is the result", do step 7. Each other
request starts at step 1. A request for the description of a run that is not
settled is permitted: its body lists the open tasks under "Not done".

## Steps

1. **Confirm that the run is settled.** Run `horch ledger status` with no pipe.
   Check: it exits 0. On exit 1, stop. Send the operator each item of the
   `Unsettled:` line by name. Do not cancel or abandon an item to settle the
   run.

2. **Gate the run-branch tip.** Read the tip with `git rev-parse <branch>`.
   Search for a gate of this tip:
   `horch ledger events | grep "Run gate on <tip>:"`. When the last line says
   `exit 0`, go to step 3. Otherwise run `horch ledger run gate`, or give it to
   1 worker when the check is long.
   Check: the last line for this tip says `exit 0`. On a red gate, stop and
   give the failure to a worker as a ledger task. Then start again at step 1.

3. **Push the run branch.** Find the LFS rules first:
   `git grep -l "filter=lfs" <branch> -- .gitattributes "**/.gitattributes"`.
   Exit 0 means that an LFS rule exists. Then run
   `git lfs push --all <remote> <branch>` before the branch push: a host can
   refuse a branch whose LFS objects it does not have. Then run
   `git push <remote> <branch>`. Never use `--force`.
   Check: `git ls-remote <remote> refs/heads/<branch>` prints the tip of step
   2. When an LFS rule exists, `git lfs push --dry-run --all <remote> <branch>`
   exits 0.

4. **Find or make the PR.** Run `gh pr view <branch> --json number,url,state,baseRefName`.
   - State `OPEN`: use this PR. When the argument `<base>` differs from
     `baseRefName`, run `gh pr edit <number> --base <base>`.
   - No PR exists: run `gh pr create --base <base> --head <branch> --title
     "<goal of the run>" --body "Run <slug>"`. Step 6 writes the full body.
   - State `MERGED` or `CLOSED`: stop and ask the operator.
   Check: `gh pr view <branch> --json state,baseRefName` says `OPEN` and the
   correct base.

5. **Write the PR body to a file.** Keep the files out of the tree, in a
   temporary directory `<tmp>` (`mktemp -d`).

   ```bash
   gh pr view <branch> --json body -q .body > <tmp>/old.md
   bash <skill-dir>/scripts/pr_body.sh --goal "<goal>" --base <base> \
     --existing <tmp>/old.md > <tmp>/body.md
   ```

   The script prints the goal, 1 line for each landed task, the run gate of the
   tip, the tasks that are not done, and the commits. It keeps each
   `horch:task` section of the old body, because `horch ledger finish` edits
   those sections. Then edit `<tmp>/body.md`:
   - Add each other check that ran, with its result, to "Checks that ran".
     Add only a check whose result you have.
   - Give the reason for each task under "Not done". Add each open question.
   - Keep text that a person wrote in `<tmp>/old.md`. The script does not copy
     it.

   Check: the script exits 0. `grep -n "FILL IN" <tmp>/body.md` prints nothing.
   `grep -nE "/(Users|home)/" <tmp>/body.md` prints nothing: a PR body can be
   public. `wc -c < <tmp>/body.md` is below 65536, the GitHub limit. When it is
   not, delete the "Commits" section.

6. **Update the PR description.** Run
   `gh pr edit <number> --body-file <tmp>/body.md`.
   Check: `gh pr view <number> --json body -q .body` contains the "Goal",
   "Landed tasks", "Checks that ran" and "Not done" headings.

7. **Print the results for the operator.** Use this form:

   ```text
   PR: <url> (open, base <base>). You merge it.
   Run it: <the 1 command that runs or plays the result, with its folder>
   Files:
   - <absolute path of each deliverable>
   Questions:
   - <question>. Recommendation: <option and reason>.
   ```

   Write `none` for an empty list. A deliverable in a worktree that the run
   cleaned is gone: give the path in a checkout that exists.
   Check: `ls -d <path>` exits 0 for each path. The command names a file or a
   target that exists in that folder.

8. **Open a file only when the operator asked to see it.** For an HTML, PNG or
   MP4 deliverable, run `open <file>` on macOS or `xdg-open <file>` on Linux.
   Check: the command exits 0. Without that request, do not open a file.

## After the merge

The operator merges the PR and tells you. Then run `horch ledger run close`.
It refuses until the run is settled, a passing gate exists for the current
tip, and the PR is merged. When the operator declines the PR, run
`horch ledger run close --pr-declined "<reason>"`.

## Rules

- Never run `gh pr merge`, and never turn on auto-merge.
- When a commit lands on the run branch after step 2, start again at step 1.
- Report a command that failed as failed. Do not report a push, a gate or a PR
  without the output of its check.
