- `horch ledger add-map --dry-run` prints a parallelism report: the parallel
  ratio, the false waits, the waves, the serial chains, the files that many
  tasks share and the `Own` overlaps with no blocker between them. `--json`
  prints the report, the problems and the shortlists as JSON.
- The report shows evidence for each god file from 3 sources: this map, the past
  runs of the project and git history. Beside it stands the judgement from
  `## God files` in `MAP.md`: `break down` or `leave`, with a reason. A file
  with no judgement comes first. This evidence never refuses a map.
- Tasks can share 1 worktree and 1 build folder. `add-map` puts 2 to 4 tasks of
  the same wave and the same blockers, with separate `Own` paths, in a group.
  `--dry-run` shows the groups and the worktrees that they save. A
  `**Worktree:**` line in a ticket names a group, or says `isolated` or
  `shared`. A ticket with `**Breaks down:** <path>` runs alone and lands first.
- In a group, `horch ledger worktree new <group>` creates or joins the worktree,
  and `horch ledger commit` refuses a path outside the `Own` list of the task.
  `horch ledger finish` checks the committed work without the uncommitted files
  of the other tasks. The group lands once, when its last task finishes.
- New: `horch ledger task-own add <task> <path> --reason "<why>"` lets an open
  task change 1 more path. `horch ledger group land <group>` lands the finished
  tasks of a group whose last open task was cancelled.
- `horch ledger add-map` and `horch ledger refresh` are stricter about
  `**Own:**`. A folder ends in `/` and has a reason:
  `` `src/config/` (the new split files) ``. A path in `ai_docs/` and a whole
  crate, such as `crates/app/` or `crates/app/src/`, are refused. To fix an old
  ticket, name its files, or a narrower folder with a reason.
- The Triage timeline of the Run Board has the lanes `By worktree` and
  `By resource`. Check-in shows the shared worktree of a task and how many
  workers are in it.
- Release notes of this project are now 1 file for each change,
  `changelog.d/<kebab-slug>.md`. The release joins them into `CHANGELOG.md` and
  removes them, so parallel tasks no longer conflict on that file.
