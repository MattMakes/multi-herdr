# An older horch keeps its ledger, and a fleet runs from the folder of its build

A horch process that runs for a long time, the supervisor of a worker or the
watchdog of a run, keeps the code of its version in memory. A newer horch
used to move the schema of the shared task ledger forward on its first open,
and every older process then refused the file on each check-in, with no way
back but a restart of the fleet. 3 rules now keep a running fleet at work
through an update.

The ledger records a floor beside its schema version: the lowest
`schema::VERSION` of a horch that can still use the file. The version is
`PRAGMA user_version` and the floor is `PRAGMA application_id`, so a horch
reads both before it knows any table. A horch uses a newer file as it is when
the floor is not above its own version.

Nobody writes the 2 numbers. `schema::MIGRATIONS` lists the migrations, `VERSION`
is the place of the last one, and `FLOOR` is the place of the last one that an
older horch cannot work with. An entry says so in 1 of 2 fields:

- `breaks_schema`: a table, a column or a rule that was there is changed or
  gone, or a new column needs a value. A test compares the schema before and
  after each entry, and it fails when the field is wrong in either direction.
- `breaks_meaning`: the reason why an older horch must not use the rows although
  the schema only grows. No test can see that. The first entry is such a
  migration: an older horch ignores a review loop and starts the tasks that
  wait for it.

A horch does not run a migration that raises the floor while a worker
supervisor, a finish run or a run watchdog in the ledger is alive: the
migration fails with their names, and the file does not change.
`horch install` asks the same question before it replaces the installed
binary. Every way to install runs the `install` of the new build (`horch self-update`, the update at fleet
start, `scripts/install.sh`, `just install`), so the check also protects a
fleet of a version that does not know it. `HORCH_ALLOW_LEDGER_MIGRATE=1`
passes both checks.

`horch install` keeps each build in `<data root>/versions/<version>-<digest>/`
and copies it to the bin folder as before. `horch fleet` and
`horch orchestration` start again from the kept copy of their build. A pane
gets the folder of its horch first on `PATH`, so every command of a fleet
runs the build that started the fleet, also after a newer build is installed.

## Consequences

- A file with no floor (`application_id` 0) was written by a horch that
  refuses every newer version, so any migration of it counts as one that
  locks its users out. `horch ledger step-back` sets the floor back to 0 for
  the same reason ([ADR 0274](0274-the-ledger-can-go-1-schema-back.md)).
- An install that cannot read the ledger stops with an error, because it cannot
  tell which processes it would lock out.
- The test compares the stored text of each table, because `ALTER TABLE ADD
  COLUMN` only appends to it. A table that is built again with another text
  counts as a break.
- The migrations before the list stay as they are. No released horch of their
  time knows a floor.
- The folder name has the first 6 bytes of the SHA-256 of the binary, because
  2 builds from source can have 1 version. The installed copy finds its
  folder by the same digest.
- `horch install` deletes the folders of other builds only when no process
  in the ledger is alive. A fleet whose folder is gone falls back to the
  installed horch on `PATH`.
- An install does not restart a watchdog that runs from a kept copy. It
  still restarts one that runs from the bin folder.
- `horch self-update` from a kept copy installs to the bin folder that the
  copy was installed to (`bin-dir` in its folder), and not into the folder of
  the copy.
- An install that is held exits with 3. The update at fleet start then goes
  on with the running version and tries again at the next fleet start.
- A command from outside a fleet that starts a missing watchdog starts it on
  its own build. The floor and the migration check keep that safe.
- The tests of the folders and of the restart run on unix. CI only builds
  on Windows.
