# Cross-process locks are directories published with their owner

`DirLock` in `crates/horch-core/src/fsx.rs` is the 1 cross-process lock. It
generalizes the ledger's mkdir spinlock and the telemetry pid lock. The holder
records who it is in an owner file, and the lock directory appears together
with that file by an atomic rename that does not replace an existing lock.
A lock whose owner is dead, or that is older than its stale limit, is
broken. Breaking is coordinated, so 2 processes that see the same stale lock
cannot remove each other's fresh lock.

## Consequences

- The owner is written into a staging directory that is then renamed to the
  lock path, so a lock is never seen without its owner. A holder whose owner
  write is slow (a full fsync on macOS under I/O load can take seconds) is
  not taken for one that died before it wrote.
- The rename fails when the target exists. A plain `rename` replaces an
  empty directory, which is the lock of an older binary between its
  `create_dir` and its owner write.
- The staged owner file is written without a temp file and without fsync.
  Nobody reads it before the rename, and a lock lives no longer than its
  holder.
- The owner file holds the host name. A pid is checked for liveness only on
  the same host, because a pid on another host (a shared filesystem) cannot
  be checked.
- The owner file holds a random nonce per acquisition, and a guard removes
  the lock only while the file still holds its nonce. A holder that outlived
  the stale limit may have had its lock broken and taken by another process.
- Without coordination the slower of 2 breakers removes the lock that the
  faster one has just taken. A breaker first takes an exclusive `flock` on
  the directory of the lock, then a breaker directory, and checks again that
  the lock is stale. The kernel drops the `flock` when the process dies, so
  it is never left behind. The breaker directory stays so that binaries from
  before the `flock` are still excluded, and a leftover one is removed, under
  the `flock`, once it is old.
- The `flock` is unlocked before its file is closed. A child forked by
  another thread shares the open file until it execs, and a close alone
  leaves the `flock` held while any copy is open.
- A lock directory is renamed before it is deleted, so a process that takes
  the lock in the meantime is not removed with it.
- Liveness is decided with `procid::alive`, which checks the pid and the
  process start time. A pid alone can name a later program.
- `pid_alive` rejects pid 0 and values above `i32::MAX`. As `kill()` targets
  they name a process group or every process. On Windows it opens a process
  handle and does not run `tasklist`: no process spawn, and no text match
  that could find the pid inside another number.
