# Usage limits are read only through each harness's own client

horch reads the usage limits of every pool through the client of the harness
that draws on it: a control request to `claude`, the app server of `codex`,
the `/usage` slash command of `agy`. So horch never holds a provider
credential. The probes in `crates/horch-core/src/routing/quota_probe.rs` are
the only routing code that starts a process, and only the quota snapshot
calls them.

The google pool is the operator's Google account, and every Antigravity
model draws on it, whoever made the model. Its windows are not pool-wide:
each window limits only the models of its group, so a reading is scoped by
its bucket id. A bucket id that horch does not know is unscoped and limits
every model, which is the conservative choice.

## Consequences

- Every reading is normalized on the way in. A window is named by its
  duration, never by its position, `used` is a fraction, and times are UTC.
  Account ids, emails and dollar amounts never leave the parsers.
- opencode-zen has no quota endpoint. A usage-limit refusal starts a
  cooldown instead of a reading.
- The google probe spends no quota: a slash command in `agy` print mode runs
  no model turn. The field names of its output are undocumented: the
  parser reads what `agy` 1.4.3 printed.
- `agy -p` without a login opens a Google sign-in page in the browser, and
  `agy models` does not. So `agy models` runs before each `agy -p` that no
  person started. When it reports no login, or does not answer, `agy -p` does
  not run.
- Some plans count the Argon models in their own group and others count
  them against the Gemini buckets, so a Gemini bucket also limits Argon when
  no Argon group exists. The model family is tested for Argon before Gemini,
  because an Argon model id also contains `gemini`.
- A probe runs with no stdin and under a deadline, and is killed when it
  does not exit in time. Threads read both pipes while the child runs: a
  child that writes more than the pipe buffer blocks until someone reads, so
  reading only after the exit would wait for the whole deadline.
- The reader threads are not joined. A process the child started can still
  hold the pipes open after the child exits, and a join would hang.
- A version probe takes the version line from stdout or stderr, because some
  harnesses print `--version` on stderr.
