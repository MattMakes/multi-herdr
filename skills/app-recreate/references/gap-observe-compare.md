# Run effects and observe-compare

## Design

`observe-run` records the process-level effects of 1 sandboxed run in
`C/runs/<run-id>/run.json`. `observe-compare` compares 2 such records of 1
task and writes 1 compare record.

Normalization: in each normalized text and digest, the absolute path of the
run folder becomes `<run>`, then the run id becomes `<run-id>`. The output
digest is taken after the redaction. Nothing else changes.

New fields of `run.json` (schema `observation-run`):

- `stdout.normalized_sha256`, `stderr.normalized_sha256`: the SHA-256 of
  the whole captured stream, redacted and normalized. `null` when the
  redaction did not end `done`.
- `effects.wall_seconds`: seconds from the launch to the end of the capture.
  `null` when the launch failed.
- `effects.files`: each entry under `cwd/` and `tmp/` after the cleanup:
  `path` (normalized, escaped, redacted), `type` (`file`, `dir`,
  `symlink`, `other`), `bytes` and `normalized_sha256` (a file: its bytes; a
  symlink: its target). `state` is `complete`, `partial` (a limit or a gap,
  `reason` names each) or `unknown` (no walk).
- `effects.processes`: `state` `sampled` or `unknown`, `interval_ms`,
  `seen` (distinct child processes seen, the start process not counted) and
  `names` (each command name seen). A sample is a lower bound.

Command: `recreate observe-compare --task <C> --left <run-id> --right
<run-id>`. It reads each `run.json` through `authority.trusted`
(`retry=False`) inside `state.transition`, and refuses a record that is
larger than 8 MiB, nests too deep, fails its schema, or names another task
or run. The record is `C/observe-compare/<left>.<right>.json` (schema
`observe-compare`), written with `authority.record`.

Each part (`exit`, `stdout`, `stderr`, `files`) gets `equal`, `different`
or `not_comparable`, with a reason. The verdict is `different` when 1 part
is different, else `not_comparable` when 1 part is not comparable, else
`equal`. Wall time and processes go to `info` only: they are not part of the
verdict.

Exit codes: 0 the record is written (any verdict), 1 internal error (the
record fails its schema), 2 caller mistake or a refused input.

Limits: 2000 file entries, a folder depth of 32, a path of 1024 characters,
64 MiB for 1 file digest and 256 MiB of file digests for 1 run, 256 process
names, 100 paths in each list of the compare record.

## Use

The operator runs both commands, because `observe-run` does not start
inside a sandboxed pane (see [threat model](threat-model.md)). Run the 2
programs with the same arguments and input, then compare the 2 run ids that
`observe-run` printed:

```
recreate observe-run --task <C> -- /bin/sh -c 'printf a > out; echo done'
recreate observe-run --task <C> -- /bin/sh -c 'printf b > out; echo done'
recreate observe-compare --task <C> --left r-1111111111111111 --right r-2222222222222222
```

stderr prints `recreate observe-compare: different (files)`. In the record,
`parts.files.changed` is `["cwd/out"]`, and `exit`, `stdout` and `stderr`
are `equal`. A role reads the record from `C/observe-compare/`: it is
contaminated material and never crosses to `D` or `K`.

What a result means:

- `equal`: each part has the same normalized value in both records.
- `different`: at least 1 part has a known difference. The part names it.
- `not_comparable`: a part is missing, incomplete or not known in 1 record
  (an older record with no `effects`, a truncated or suppressed output, a
  run that did not exit by itself, a `partial` or `unknown` file walk). It is
  never `equal`.

## Limits

- The file walk runs after the cleanup. When the cleanup failed, the walk
  does not run and `files.state` is `unknown`.
- A file with more than 1 link gets no digest, because a link can point at a
  file outside the run folders. A file that cannot be read gets no digest.
  Each case makes the walk `partial`.
- A path that the redaction changed makes the walk `partial`.
- Process sampling checks every process of the host each 50 ms with the
  Seatbelt mark files of the run. A child that lives less than 1 interval
  can be missed, so `seen` is a lower bound.

## Not done

- Changed and removed files: the run folders `cwd/` and `tmp/` start empty,
  so a run can only create entries. A file that the run made and removed is
  not seen: no file event trace exists without a new permission.
- Process sampling on Linux: the `bwrap` run has its own PID namespace, and
  the membership check uses Seatbelt. `processes.state` is `unknown` there.
- Process arguments and exit codes of children: the sampler reads only the
  command name, so no argument text of the outside app enters the record.
- Reads, network attempts and other system calls: the sandbox denies them,
  but it does not report them to `recreate`.
- Wall time and processes in the verdict: both change from run to run, so
  they go to `info` only.
- A runner for the internal app: `observe-run` reads only the system folders
  and `C/quarantine`, so the internal app must be in one of them.
- A line-level output diff: `run.json` holds a digest and a 4000-character
  tail, not the whole output, so the record names the different stream only.
