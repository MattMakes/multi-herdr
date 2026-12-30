# Ticket format (contract C1)

Producer: the ticket-writer (`teammates/ticket-writer.md`). Consumer: `horch ledger add-map`
(`crates/horch-core/src/taskledger/map/`). Decisions D2, D5, D12 and D14 of
`docs/specs/trace-fixes.md` set this contract. `trf_02_*` tests pin the ticket-writer's examples to
it.

A spec and its tickets live in the plan folder of the run: the spec is `ai_docs/plans/<slug>/spec.md`,
and the tickets and their map are in `ai_docs/plans/<slug>/tickets/`. They are useful only while the
feature is built, and they do not merge as documentation.

## 1. Ticket file

A ticket is 1 file, `ai_docs/plans/<slug>/tickets/<NN>-<name>.md`, numbered from `01` in dependency order.

### 1.1 Field block

The block is the first lines after the `# NN: Title` heading. One field per line, in this order.
Unknown fields are an error in `add-map`, `add`, `task` and `refresh` when the ticket has the
`horch-ticket` line. `add` and `task` take some values from flags, so there a missing field is no
error. Values in backticks are literal.

```
<!-- horch-ticket: 1 -->
**Persona:** primary `<teammate>`, fallback `<teammate>` · **Parallel:** yes|no
**Runs on:** primary harness `<harness>` model `<model>` effort `<effort>`, fallback model `<model>` · **Approved:** `<model>`   (optional, each part too)
**Kind:** feature|quality|refactor|security|docs|report
**Category:** <category>           (optional, 1 of the 16 category words)
**Review:** none|light|full
**Check:** `<command>`            (or the word none, meaning "this ticket has no check")
**Skills:** `<skill-id>`           (optional, 1 to 3 ids)
**Own:** `<path>`, `<dir/>` (<reason>)   (omit only for report tickets)
**Breaks down:** `<path>`          (optional)
**Worktree:** <group-name>|isolated|shared|none   (optional, none only with Kind: report)
**Do not touch:** `<path>`         (optional)
**Phase:** `<workflow id>/<phase id>`        (optional, for example `wf-new-feature/06`)
**Reviewers:** `<teammate>`, `<teammate>`    (optional)
**Orchestrator:** decide|plan                (optional, a step that no worker does)
**Fan-out:** `<path of the MAP.md>`          (optional, with Team or Member)
**Team:** `<teammate>`, `<teammate>`         (optional, only with Fan-out)
**Member:** <number or range> x `<teammate>` · model `<model>` · skills `<skill-id>`   (optional, 1 line for each kind)
**Teamwork:** split|same|together · at least <number>   (optional, only with Member)
**Loop:** fix `<phase id>`, `<phase id>` · max <1 to 5> · report `<path>.md`   (optional, the report part too)
```

- `horch-ticket` is the format version. The parser refuses a version it does not know, instead of
  misreading it.
- `Persona`: the primary is required. The fallback is optional. `Parallel` defaults to `yes`. The 2
  can be the same teammate only when `Runs on` makes the 2 starts differ in harness, model or effort.
- `Runs on`: what each teammate of `Persona` runs on for this ticket
  ([ADR 0301](../adr/0301-a-ticket-says-what-its-teammates-run-on.md)). An absent part is the value
  of the teammate file.
  - Each start of the worker obeys it: automatic, by hand, retry, replacement and fallback. A resume
    keeps what it ran with. horch never replaces the choice with a fallback of the teammate file.
  - A harness that is not the one of the teammate needs a `model`.
  - `add-map`, `add-map --dry-run`, `add`, `task` and `refresh` refuse a harness that is not on this
    computer, a model that horch does not know for the harness, an effort that the model does not
    have, and another harness for a teammate with `sandbox`, `spawn_only` or
    `horch_access: report`. The text names the repair.
  - Text that horch cannot obey is refused too, so it never starts the default: a wrong word, a
    second line, another spelling (`Run on`, `Runs-on`), no bold, a list item, a place on the line
    of another field, a line outside the field block, or a ticket with no `horch-ticket` line. Text
    below the first `##` heading or in a code fence is no field.
  - When Codex does not list its models, a model that horch does not know is refused with that
    error and a request to try again.
  - The commands that queue a ticket and `horch spawn` print a `NOTE` with what the teammate loses
    on another harness, such as its MCP servers or a denied tool. The event `auto_spawned` names it
    for an automatic start. `horch spawn` refuses `--model` and `--effort` when the ticket names another value.
  - `Approved` names a model that needs the approval of the operator: a model of a reserved tier, a
    model that can cost money outside your subscription, or a model that trains on its input. Only
    the operator gives it. `horch ledger status`, the commands that queue a ticket and `horch spawn`
    name each ticket whose approval no workflow of the operator shows. A worker cannot queue a ticket
    with `Approved`. A ticket that joins a team or replaces a `Fan-out` ticket has only the approvals
    that the expanded ticket gives to the same teammate, so the map of a lead approves no model.
- `Kind` sets the default `Review`: `feature`, `docs` and `report` give `none`. `quality`,
  `refactor` and `security` give `full`. An explicit `Review` wins.
- `Category`: 1 of `godot`, `unreal`, `blender`, `apple`, `video`, `ddd`, `rust`, `backend`,
  `web`, `design`, `art`, `game-design`, `audio`, `product`, `fleet`, `general`. `add-map` and
  `add-map --dry-run` refuse any other word. When the line is absent, the task takes the category
  that a strict majority of its `Skills` have, else the category of the first skill that has 1.
  When no skill has a category, the task is `general`, and `add-map` prints a `WARN` line with
  the category of the top search skill. `horch ledger show --json` shows it as `task.category`.
- `Review`: `none` has no code review. `light` is 1 round with at most 2 reviewers. `full` is at
  most 3 rounds with at most 3 reviewers per round. The `code-sweep` finish step runs the review,
  so `light` and `full` need a run that has it: `horch ledger run new <slug> --verify full`. The
  default profile `light` and the profile `minimal` do not have it, and there the ticket gets no
  code review. `horch ledger add`, `add-map`, `add-map --dry-run` and `task` then print a warning
  that names the tasks.
- `Check`: the command that proves the ticket. horch runs it before it lands the work. When the
  line is absent, the ticket inherits the run's default check. Write `**Check:** none` to run no
  check.
- `Skills`: 1 to 3 skill ids that hold the knowledge of the ticket. Omit the line when no skill
  fits. `add-map` refuses more than 3 ids and an id that is not in the skill catalog
  (`horch skills`).
- `Own`: repo-relative files and folders the worker may edit, separated by commas. The task stores
  only the paths, not the reasons. `add-map`, `add-map --dry-run` and `horch ledger refresh` refuse
  an entry that breaks 1 of these rules, with the ticket file, the line and the path:
  - An entry is a file, or a folder that ends with `/` and has a non-empty reason in parentheses on
    the same line: `` `src/config/` (the new split files) ``.
  - No path is in `ai_docs/`, which git ignores.
  - No path is a whole crate, even with a reason: the repository root, a folder that holds crates
    (`crates/`), a crate root, or the `src/` of a crate. A narrower folder is allowed with a reason.

  In a project with a `changelog.d/` folder, a ticket with an operator-visible change owns its own
  `changelog.d/<slug>.md` and never `CHANGELOG.md`
  ([ADR 0239](../adr/0239-release-notes-use-changelog-fragments-joined-at-release.md)).

  2 tickets with the same path in `Own` never run at the same time. In this repository, a ticket
  that adds a test file therefore does not list `crates/<crate>/tests/all.rs` for its 1 `#[path]`
  and `mod` pair. It names the pair in its steps and has `**Worktree:** isolated`. In an isolated
  worktree, horch lands a file outside `Own` and reports it as `outside Own`. In a shared worktree
  it refuses the commit. `.gitattributes` sets `merge=union` for `tests/all.rs`, so git keeps the
  pairs of both tickets. A ticket that changes `all.rs` in another way lists it.
- `Breaks down`: the god files that the ticket splits, separated by commas. Each one is a file, not a
  folder, is not in `ai_docs/`, and is covered by `Own`. The ticket runs alone in its own worktree
  and lands before the tickets it blocks.
- `Worktree`: overrides the worktree that `add-map` computes for the ticket
  ([ADR 0240](../adr/0240-disjoint-tasks-share-a-worktree-with-isolated-index-commits-and-group-close.md)).
  - `<group-name>` shares 1 worktree with the other tickets of that name. The name has 1 to 40
    characters from `a-z`, `0-9` and `-`, and does not start with `-`. `add-map` refuses the group
    when a member has `Breaks down`, `Parallel: no`, `Kind: report`, `Fan-out` or no `Own`, when the
    `Own` paths of 2 members overlap, or when the members differ in wave or blockers.
  - `isolated` gives the ticket its own worktree.
  - `shared` uses the main checkout, 1 task at a time, for large assets.
  - `none` gives a ticket with `Kind: report` no worktree. Its `Check` runs in the main checkout,
    and that checkout can have uncommitted changes. `add-map` refuses `none` on any other ticket.
  - Without the line, `add-map` groups the tickets that can share a worktree (section 3.2).
- `Do not touch`: optional paths the worker must not edit.
- `Phase`, `Reviewers`, `Orchestrator`, `Fan-out`, `Team`, `Member`, `Teamwork` and `Loop` belong to
  a workflow. A ticket has at most 1 line of each, except `Member`. horch reads them only in the field block of a ticket with a `horch-ticket` line.
  `add-map` stores `Phase` in `tasks.phase`. The other values stay in the stored ticket text.
  - `Phase`: the workflow id (`wf-`, then `a-z`, `0-9` and `-`), a `/` and the 2 digits of the
    phase.
  - `Reviewers`: the teammates that review the code first. Each one is in the roster. `add-map`,
    `add`, `task` and `refresh` refuse a teammate that runs in a `sandbox` and cannot use `Write`:
    it has no way to deliver its findings.
  - `Fan-out`: the map whose tickets replace this ticket. `horch ledger requeue` refuses such a
    ticket and names `horch ledger add-map <map> --into T-<n>`.
  - `Team`: the teammates that the tickets of the `Fan-out` map can name. Each one is in the roster.
    Each ticket of that map needs a check, so `add-map --into` refuses `Check: none`. A ticket that
    waits at a gate also needs `--answer` ([task-ledger.md](task-ledger.md) section 5.5c).
  - `Orchestrator`: the orchestrator does this ticket itself, and the body is its prompt
    ([ADR 0302](../adr/0302-a-ticket-says-that-the-orchestrator-or-a-team-does-it.md)). `decide`
    ends with a file. `plan` ends with the map of a team, so it needs `Fan-out`. The ticket has no
    `Persona`, `Runs on`, `Check` or `Own`, and with `decide` also no `Kind`. `add-map` refuses a
    `Gate` on `decide`: put it on the ticket after it.
  - `Member`: 1 kind of teammate of a team, for example
    `2 to 6 x `researcher` · harness `codex` model `sol` effort `high` · skills `tdd``. Only the
    number and the teammate are needed. ` · **Approved:** `<model>`` can follow, as in `Runs on`. A
    team has at most 12 members, the sum of the highest numbers. The ticket has no `Persona` or
    `Runs on`, because each `Member` line names its teammate. `Member` replaces `Team`.
  - `Teamwork`: `split` (the default) gives each member its own part and needs `Fan-out`. `same`
    gives each member the same task, for reports only. `together` tells each member the goal and the
    other members, with or without `Fan-out`. `at least <number>` lets the next ticket start when
    some members failed. Without it, the next ticket waits for all.
  - A team with no `Fan-out` has no planner: horch makes 1 ticket for each member. Each number is
    fixed, and the ticket has `Kind: report`. `{member}` becomes 1, 2, 3 in the text, in `Own`, in
    `Do not touch` and in `Check`. The name of the report holds it, as in `docs/answer-{member}.md`,
    and so does each path of `Own`. So each member writes its own report.
  - `add-map`, `add` (also its `--own`), `task` and `refresh` refuse an `Orchestrator`, `Member` or `Teamwork` line with
    a wrong word, another spelling, another form or another place, as they do for `Runs on`.
  - Work that a cancelled member left in a shared worktree never lands by itself: the orchestrator
    decides, see [task-ledger.md](task-ledger.md).
  - A ticket with a wrong `Orchestrator`, `Member` or `Teamwork` line is work for nobody. The board
    and the heartbeat name it to the orchestrator until the ticket is correct.
  - `Loop`: the phases that fix the findings of this review, and the highest number of review rounds.
    `add-map` refuses a `Loop` that names only `Orchestrator: decide`, because no teammate can fix it.
    The optional last part names the report with the verdict, a `.md` path inside the project.
    `horch workflow plan` writes it when the report is in `ai_docs/`, because `Own` cannot name that
    path. `horch ledger done` reads the first `.md` file of `--output`, else this report, else the
    first `.md` file in `Own`. It looks in the worktree of the task, in the copy that the cleanup
    kept, on the run branch, and in the main checkout, in this order.

### 1.2 Body

After the field block: `## Goal`, `## Requirements` (when the spec has requirement ids),
`## Steps` and `## Done when`. The body names real paths and real commands.

### 1.3 Example ticket

```markdown
# 01: Read the retry limit from the config file

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Category:** backend
**Review:** light
**Check:** `cargo test -p app-core -- retry_limit`
**Skills:** `tdd`
**Own:** `crates/app-core/src/config.rs`, `crates/app-core/tests/retry_limit.rs`
**Do not touch:** `crates/app-core/src/net/`

Spec: `ai_docs/plans/retry-limit/spec.md` (section 3).

## Goal

A user sets `retry_limit` in `app.toml`, and every request retries at most
that many times.

## Requirements

- **RL-01**: `retry_limit` in `app.toml` sets the limit. The default is 3.

## Steps

1. Write the test `retry_limit_from_file` first.
2. Read `retry_limit` in the config loader. Refuse a negative value.

## Done when

The Check passes, and a negative value gives an error that names the key.
```

### 1.4 Example break-down ticket

The first lines of a ticket that splits a god file:

```markdown
# 01: Split the config loader into 1 file per section

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** refactor
**Category:** backend
**Review:** light
**Check:** `cargo test -p app-core -- config`
**Own:** `crates/app-core/src/config.rs`, `crates/app-core/src/config/` (the new split files)
**Breaks down:** `crates/app-core/src/config.rs`
**Worktree:** isolated
```

## 2. Map file

`ai_docs/plans/<slug>/tickets/MAP.md` schedules the tickets.

- A `Spec:` line names the spec path.
- An optional `Private:` line above the table lists, in backticks, the files that must stay out of the
  remote repository. When the run has a remote and git does not ignore 1 of them, `add-map` and
  `add-map --dry-run` refuse the map. A rule in a `.gitignore` counts only when the run branch has
  it too, because each worktree comes from that branch. The 2 ways out are a run that
  `horch ledger run new <slug> --no-push` makes, and a new plan with the answer `private=no`.
  - `horch workflow plan --out` writes the line when the workflow has a question with the id `private`
    and its answer is `yes`. The line has the outputs and the `Own` paths of each ticket, and `./` when
    a ticket changes the product. An answer `no` writes no line.
  - A line with no path in backticks is an error. A map without the line has no such check.
  - A dry run compares the map with the run that it finds. With no run, only `add-map` can refuse.
- The first table has 1 row per ticket and the columns `#`, `Title`, `Blocked by` and `Wave`. The
  title links the ticket file by its name relative to the map.
- `Blocked by` holds ticket keys of the same map (`01`, `1`) or `T-<n>` tasks already in the run.
  An empty cell means no blocker.
- The map has no `Areas` column. The persona, the check and the owned paths live in the ticket.
  A `Persona` or `Parallel` column, when present, wins over the ticket's line.
- An optional `Gate` column makes a workflow gate. A cell with a question, with or without an
  `operator:` prefix, queues the ticket held with `held_reason = gate: <question>`. When its
  blockers are done, horch asks the orchestrator the question once, and
  `horch ledger requeue T-<n> "<reason>"` opens the gate after the operator approves. An empty
  cell or `none` is no gate. `horch workflow plan --out` writes this column
  (`docs/specs/task-ledger.md` section 5.7).
- A `Gate` cell can give a default answer and a time:
  `operator (default yes after 30s): Create a demo video of the changes?`. The default is `yes` or
  `no`, and the time is `5s` to `3600s`. A cell needs both or neither. `add-map` refuses each other
  text in parentheses after `operator`, and a default on a ticket that another ticket waits for.
  `horch ledger gate answer T-<n> yes|no` answers such a gate
  (`docs/specs/task-ledger.md` section 5.5c).
- Wave 1 is every ticket with no blockers. Wave N is every ticket whose blockers are all in
  earlier waves.
- Below the table: `## Waves`, `## Critical path` and `## Open questions`, then the optional
  judgements `## God files` and `## Worktree groups` (section 2.2).

### 2.1 Example map

```markdown
# Map: retry limit

Spec: `ai_docs/plans/retry-limit/spec.md`

| # | Title | Blocked by | Wave |
|---|---|---|---|
| 01 | [Read the retry limit from the config file](01-retry-limit-config.md) |  | 1 |
| 02 | [Apply the retry limit to every request](02-retry-limit-requests.md) | 01 | 2 |

## Waves

- Wave 1: 01
- Wave 2: 02

## Critical path

01 -> 02

## Open questions

None.
```

### 2.2 Judgements

A god file is a judgement, not a rule
([ADR 0238](../adr/0238-contention-rules-live-in-1-module-and-god-file-evidence-never-refuses-a-map.md)). The
ticket-writer writes each judgement first. The orchestrator and the operator can change it.

- `## God files`: 1 bullet per file, with 1 sentence of reason. `(in <keys>)` names the break-down
  tickets and is optional.
  - `` - `<path>`: break down (in <keys>) - <reason> ``
  - `` - `<path>`: leave - <reason> ``
- `## Worktree groups`: 1 bullet per group, or per set of isolated tickets, with 1 sentence of
  reason. `add-map` follows a bullet before it computes a group. The `Worktree` field of a ticket
  comes before a bullet. A ticket that a bullet isolates also leaves a group that names it.
  - `- group <name>: <keys> - <reason>`
  - `- isolated (<keys>): <reason>`
- The separator before a reason is `-`, `--` or an em dash. `add-map` reports no error for a line
  that it cannot read as a judgement. `Worktree groups` in the report shows such a bullet.

### 2.3 Example judgements

```markdown
## God files

- `crates/app-core/src/config.rs`: break down (in 01) - 2 tickets each add a section, and each section can have its own file.
- `crates/app-core/src/main.rs`: leave - it has 60 lines, and its tickets already run in sequence.

## Worktree groups

- group config-split: 02, 03 - both start from the split of 01, and their files do not overlap.
- isolated (04): it changes `Cargo.toml`, so each build of its siblings would start again.
```

## 3. What `add-map` does with a ticket

- It queues 1 task per map row, with the ticket's personas, `Check`, `Skills`, `Own`, `Do not touch`
  and worktree group.
- It stores the ticket text and its sha256 on the task (`ticket_snapshot`, `ticket_sha`). `claim`
  prints the snapshot, then the path.
- When the ticket names skills, `claim` prints 1 line before the snapshot:
  `LOAD FIRST: run horch skills read <id> for each of: <ids>. Do this before your first edit.`
  `horch spawn` puts the skills of each task that the worker can claim in its skill bundle.
  `horch ledger add` and `horch ledger task` take `--skill <id>` (repeatable) for the same data.
- `add-map --dry-run` parses the map and every ticket, and reports each error without a change.
- It stores the `Category` on the task, and a `gate:` hold from the `Gate` cell.
- `add-map` and `add-map --dry-run` print 1 shortlist line per ticket: its category, its persona
  and the top 3 specialists of the category with a generic teammate.
- `horch ledger refresh T-<n>` reads the edited ticket of a queued or held task again, with the
  same format checks, and replaces the stored fields and the snapshot.

### 3.1 The parallelism report

`add-map --dry-run` prints evidence for the judgements of section 2.2, also when it reports a
problem. `--dry-run --json` writes the problems, the shortlists and the same report as JSON.

- `God-file evidence` lists each file that the map, the past runs in the task ledger or the git
  history mark as contended. Each file shows its numbers beside the written judgement. A judgement
  of several files is printed once, with the numbers of each file below it.
- `Worktree groups` lists each group with its tickets, wave, blockers and the worktrees it saves,
  beside the written judgement. It then lists each other written bullet, and each isolated ticket
  that no bullet names with the reason.
- A line `written: ... | computed: ...` follows a bullet that differs from the computed groups. It
  adds `used: ...` when `add-map` cannot follow the bullet: a `Worktree` field or another bullet
  comes first, or the tickets cannot share a worktree. The line is information, not an error.
- An entry with no judgement comes first in its list and says `no written judgement yet`.
- God-file evidence and a missing judgement never refuse a map and never change the exit code. A
  format error, an `Own` entry that breaks a rule and a `Worktree` group that cannot share a
  worktree do: `add-map --dry-run` exits 1, and `add-map` queues nothing.

`add-map` without `--dry-run` prints the God-file evidence and the worktree groups in short form
after it queues the map.

### 3.2 Computed worktree groups

`add-map` puts tickets of the same wave and the same blockers, with `Own` paths that do not
overlap, in 1 group of 2 to 4 tickets. The tasks of a group work in 1 worktree at the same time and
land once. These 8 conditions keep a ticket out of a group:

1. It has `Breaks down`.
2. Its wave or its blockers differ from those of the group.
3. Its `Check` needs a clean tree or the full workspace: `just gate`, `scripts/phase-gate.sh`,
   `cargo test --workspace` or `HORCH_BLESS=1`.
4. It has `Parallel: no`.
5. Its `Own` overlaps the `Own` of a member.
6. It has `Kind: report`, `Fan-out` or no `Own`.
7. It causes a large rebuild that stalls its siblings: `Cargo.toml`, `Cargo.lock`, `build.rs`, a
   macro crate or core shared types.
8. It is short and unblocks an urgent ticket outside the group, which would wait for the group to
   land.

`add-map` applies 1 to 6, and knows only the commands that 3 names. The ticket-writer judges 7, 8
and any other `Check` that needs a clean tree, and writes `**Worktree:** isolated` in the ticket or
an `isolated` bullet in `MAP.md`.
