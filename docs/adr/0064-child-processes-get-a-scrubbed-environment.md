# Child processes get a scrubbed environment

Every child horch starts gets an environment cleaned of what it must not
carry. `scrub_child_env` removes every forbidden variable
(`ANTHROPIC_API_KEY`) and every git repository variable. A horch
started under `git rebase -x` or a git hook has `GIT_DIR` set, and an agent
or judge that inherited it would run its git in that repository.

## Consequences

- The scrub runs after any `env` call on the command, so a caller cannot
  put a forbidden key back.
- horch never keeps a map of the whole process environment. The inherited
  environment is a struct of named fields, so a forbidden name is never
  captured and passed on.
- A detached child also gets none of the pane identity of the process that
  starts it (role, record id, workspace id, pane id). The child outlives
  that pane and serves the whole project, so it must not act as that pane.
  It also loses a `TMPDIR` that is the starting pane's private temp dir,
  which the pane removes when it ends.
- The tests check pane identity against the keys written out, not against
  the list under test: a loop over that list passes when a key is dropped
  from it or when the list is empty.
- The 1 thing horch adds is its own directory at the front of `PATH`
  ([ADR 0049](0049-workers-reach-horch-by-bare-name-on-path.md)).
