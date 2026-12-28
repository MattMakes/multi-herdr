- The check, the complexity sweep and the `run` hooks of a Codex pane take their
  sandbox from horch only. The Codex settings of the operator and of the project
  do not change it. Each command gets its own empty `CODEX_HOME`, and horch
  removes it after the command.
- In the Codex sandbox, a check gets only these variables: `HOME`, `LANG`,
  `LC_ALL`, `LC_CTYPE`, `LOGNAME`, `PATH`, `SHELL`, `TEMP`, `TMP`, `USER`, the
  ones that Codex sets for its sandbox and its proxy, and the ones that horch
  sets, for example `TMPDIR`. This is the same for a Codex pane and for a
  sandboxed Claude pane. A check that needs another variable sets it in its
  command: `JAVA_HOME=/opt/jdk ./gradlew test`.
