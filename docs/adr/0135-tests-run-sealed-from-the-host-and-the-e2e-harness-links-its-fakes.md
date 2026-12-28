# Tests run sealed from the host, and the e2e harness links its fakes

The e2e tests run horch inside a `Harness` (`crates/horch-e2e/src/harness.rs`)
with its own root, a git project and a `bin/` dir of fake programs, and a
sealed environment that is cleared of the operator's variables. The
`bin/` entries are links to the fakes Cargo built next to `horch`, not
copies. macOS scans every new executable on its first run, and under load
many fresh copies at once take seconds to start. A link to the built file
is scanned once. On unix the link is a symlink, not a hard link:
syspolicyd scans an exec late under load and reads the file by a path it
finds from the inode. With hard links that can be another harness's link,
already deleted, and syspolicyd then kills the process with SIGKILL
("Malware rejection"). The built file is never deleted.

Tests of 1 file that only read can share 1 `Harness` root and 1 server, so
that an expensive world is built once (`shared_board` in
`crates/horch-e2e/tests/run_board_api.rs`). This is the one exception to
"each test has its own root". Rust never drops a `static`, so a world in a
`static` would skip the teardown of
[ADR 0130](0130-e2e-teardown-ends-every-process-the-harness-started.md). The
`static` holds a `Weak`, and each test holds an `Arc`. The last user drops
the server and then the `Harness`, so a leaked process still fails a test by
name. `libc::atexit` was rejected: a leak aborts the process and names no
test. A count of the users was rejected: a filtered run never reaches the
count, and the server leaks.

The horch-core integration tests follow the same rule without a `Harness`:
they run the same on every host and leave the host untouched. Where a host
or an outside program behaves in a way the code depends on, the test
reproduces that behaviour in a temp dir or a stub instead of relying on the
machine it runs on.

## Consequences

- Nothing may write through a `bin/` name. `Harness::write_bin` removes an
  existing entry first, never writes through it, because it can be a link
  to a built fake.
- A test that spawns, focuses, deletes or writes builds its own world. The
  shared type gives a test the server and no `Harness`.
- With few test threads, every user of a shared world can end before the
  next one starts. The world is then built again, in a new root. A seed
  that panics leaves no world, and the next user builds its own.
- `sqlite3` is the one real program the tests use, on a fixture database
  only. It is a symlink, not a copy: macOS kills a copied system binary
  (exit 137). The fixture SQL goes to it on stdin, because it starts with
  `--`, which `sqlite3` reads as an option when it is an argument.
- `horch_e2e::bin_dir` finds the fakes from the test executable by walking
  up to the first dir that contains a fake, because how far below them the
  test executable sits depends on the Cargo version.
- The sealed environment keeps `SYSTEMROOT`, `SystemRoot`, `WINDIR` and
  `COMSPEC`. Windows needs them to start any process at all.
- The project's first branch is set with `git symbolic-ref HEAD
  refs/heads/main`, not `git init -b`: older git has no `-b`.
- `harness::DEADLINE` is the one deadline of every e2e wait. A passing run
  never reaches it, so it is generous: under the parallel full suite on a
  4-CPU Linux VM, one step of a debug build can take 10 times as long as it
  takes alone.
- Git 2.50 prints strict ISO UTC dates in the `Z` form, git 2.39 in the
  `+00:00` form. Tests that compare git output rewrite the `Z` form to
  `+00:00`, only in a whole word that is a date, so a `Z` in a name stays.
- A flock stays held while any copy of the file descriptor is open, and a
  process that another test thread spawns holds a copy of the file until
  it execs. A test that probes or takes a courier lock unlocks it before it
  closes the file. Otherwise a courier that starts while the flock stays
  held exits at once.
- A horch-core test that needs `GIT_DIR` and `GIT_WORK_TREE` set
  (`assert_decoy_untouched`) runs 1 test of the same binary in a new process
  with the variables aimed at a decoy repository, and asserts that the decoy
  did not change. The child process gets the variables, not the test
  process: the other tests of the binary run in parallel and must not see
  them.
- The fake `herdr` of the horch-core tests fails, like herdr 0.8.2, when
  the pane id does not follow the subcommand directly. horch puts the pane
  id right after the subcommand.
- Root reads anything. A test that makes a directory unreadable with mode
  000 checks readability first, and has nothing to test when the suite runs
  as root.
- The pi compaction extension is copied as a `.mts` file, so node loads it
  as an ES module whatever `package.json` is above it.
- The hand-off files that `video-direction` writes are named in their exact
  case. A lowercase name works on case-insensitive macOS file systems and
  breaks on Linux (`crates/horch-core/tests/video_pipeline_wave.rs`).
