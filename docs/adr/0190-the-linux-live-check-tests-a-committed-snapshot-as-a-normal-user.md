# The Linux live check tests a committed snapshot as a normal user

`scripts/live/linux.sh` runs `cargo test --workspace` and Godot headless in
a Linux container. By default it mounts a `git archive HEAD` snapshot, not
the working checkout, so the uncommitted edits of other workers in a shared
checkout do not break the build. Its result file is
`docs/live-checks/linux.md`.

## Consequences

- `cargo test` runs as a normal user, not root. Root ignores file modes,
  and some tests make a directory read-only to force a failure.
- The source is mounted read-only, and the target dir and HOME are local to
  the container. The script writes only under its scratch folder, builds no
  image and runs every container with `--rm`.
- The Godot download is checked against the SHA-512 list of its release
  before it runs.
- The container installs bubblewrap and socat, because the sandbox of
  Claude Code needs them on Linux and a test checks the host for them.
  `/bin/sh` stays dash, the Debian and Ubuntu default.
