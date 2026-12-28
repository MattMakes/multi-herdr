# Codex write panes run in the fleet_write permissions profile

A codex write pane launches in `FLEET_WRITE_PROFILE` (`fleet_write`), a
permissions profile that `fleet_write_profile_args` in
`crates/horch-core/src/harness/codex.rs` defines with `-c` pairs. It extends
`:workspace`. The pane's folder (codex's project roots) is writable
throughout, `.git`, `.agents` and `.aws` too, which `:workspace` keeps
read-only, so a codex worker can commit and make worktrees. `.codex` stays
read-only, because a later pane loads it. Each git config of the repository
stays read-only too, because git and horch read it outside the sandbox
(ADR 0271).
Everything else stays read-only, `/tmp` and the system temp dir as well.
`state_root` is the 1 extra writable root: `horch` keeps mail and telemetry in
it, and the pane's `TMPDIR` lives under it. Its folder `tmp` is also a root of
its own, so that no command can move or replace it. The task ledger is
read-only
([ADR 0270](0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md)).
The network is on through the proxy of Codex, and the only Unix sockets that
the profile opens are those below `tmp`
([ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md)).
The sandbox itself keeps processes apart: a sandboxed command can
signal only processes in its own sandbox (Seatbelt `signal (target
same-sandbox)`, a PID namespace on Linux). The folders of the state root in
`READ_ONLY_STATE_DIRS` stay read-only in the profile
([ADR 0267](0267-programs-that-horch-installs-live-in-the-data-root.md)).

## Consequences

- Measured in the sandbox of codex-cli 0.177.3 on macOS: `git commit`,
  `stash`, `rebase`, `fetch`, `gc`, `tag`, `worktree add`, `worktree remove`
  and `branch -D` work with the read-only config. `git config`,
  `git remote add` and `git branch -m` fail. `git push -u` and a new branch
  from a remote branch do their work, print an error and set no upstream. On
  Linux, `git commit` and `git worktree add` work.
- A `git merge` or a checkout that changes a tracked file of `.codex` fails in
  the pane. The operator, or a pane of another harness, does it.
- `read_only_git_config` gives `config` and `config.worktree` of the common git
  folder and of each submodule folder below `modules`, also when the git folder
  is not `.git`. When `extensions.worktreeConfig` is on, it also gives the
  `config.worktree` of each linked worktree, and the pane then cannot remove
  these worktrees. A folder with no repository gets no entry, because an entry
  for a missing file makes `git init` fail there.
- When `.git` is a file, the pane only reads it.
- The entries are made at the launch. A submodule or a worktree that is added
  later has no entry until the next launch.
- The hardened runner of the broker names the common git folder itself
  (`GIT_COMMON_DIR`), and refuses a main git folder that names another one.
- `pane_tmpdir` gives each pane a private temp dir,
  `<state root>/tmp/<role>`, because `/tmp` and the system temp dir are
  read-only in the profile.
- A plan pane defines the profile too. Codex lists a permissions profile in
  its `/permissions` menu only if it was defined at launch, and
  `horch mode <role> write` selects it there (X6 repro 5). The profile is
  defined in `prepare`, which knows the state root.
- `permission_args` gives a plan pane in the profile form
  `default_permissions=":read-only"`, not `-s read-only`. Only then does
  `/permissions` list Read Only, so `horch mode <role> plan` can switch
  back (X6 repro 3). It returns `None` for no mode, or a mode with no codex
  equivalent.
- A write pane selects the profile and never asks for approval.
- `write_profile_form` and `plan_profile_form` use the profile form only
  when the teammate's own args set no sandbox and no profile, because Codex
  refuses `sandbox_mode` and `default_permissions` together. A teammate
  whose own args choose a sandbox gets the plain flags, and its own args,
  later in the argv, win.
- Every mode gets `--search`, codex's live web search tool.
- `sandbox_args` runs a command in the sandbox of a codex write pane (#181)
  through `codex sandbox`, with the profile, `dir` as its project root and
  the same extra roots as the pane. The command follows the last
  arg, `--`. `codex sandbox` keeps the command in its own process group, so
  killing the group of `codex` kills the command too.
- `status_permissions` reads the newest `Permissions:` line of a `/status`
  block and joins its wrapped parts. Codex wraps that value at narrow pane
  widths, even mid-path. A wrapped part is indented under the value, and
  the next key is not.
- `status_shows` checks for `Read Only ...` for `Plan` and
  `Profile fleet_write` for `Write`, ignoring all whitespace, because a
  wrap can split any word. `/status` does not list a profile's roots, so
  only the profile name can be checked (X6 repro 5).
