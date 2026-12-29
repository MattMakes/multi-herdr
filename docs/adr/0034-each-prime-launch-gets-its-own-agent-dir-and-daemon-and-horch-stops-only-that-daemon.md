# Each Prime launch gets its own agent dir and daemon, and horch stops only that daemon

Prime Agent supervises its own agents in a background daemon that outlives
the CLI. herdr already supervises: a pane is the agent's lifetime. Left
alone, `horch done` closing a worker's pane would leave that worker's Prime
daemon running, and a fleet would accumulate 1 per spawn. So in
`crates/horch-core/src/harness/prime.rs` each launch gets its own launch
dir under the state root and its own daemon socket in it. `prime-agent
shutdown` and `prime-agent status` ignore `--daemon-socket`: they act on
every daemon whose socket is under `$TMPDIR`. With `TMPDIR` set to the
launch dir they act on this launch's daemon and nothing else. A bare
`prime-agent shutdown` would stop every agent on the machine, the
operator's own and other panes of the same fleet included.

horch stops a Prime daemon only when it can show that the current launch
started it. A daemon of another launch, or of the operator, is never
killed, and a daemon that horch cannot identify is left running with the
reason logged.

Prime reads its settings and `models.json` from 1 agent dir, so each launch
also gets its own agent dir. Every entry of the operator's dir is a link,
and only `settings.json` and `models.json` are generated. The fleet window
goes in a `models.json` that holds the override and nothing else, and only
when the operator's own files set no window for the model's provider.

## Consequences

- `auth.json` is always linked, also when the operator has none and the
  link dangles. A login or a refreshed token in the pane then lands in the
  operator's file, not in a dir that is removed.
- The agent dir is removed after the pane without following links, so the
  operator's live `auth.json` is safe. It is removed only after the daemon
  stopped, because it holds the worker records. The sessions dir stays for
  a resume. The launch and session dirs are owner only: the session files
  hold the whole conversation.
- The stop runs in its own session: `horch done` in a Prime pane runs under
  the daemon's worker, and the stop ends that worker. The stop must not end
  with it (live check X2). It needs `--force`, and it counts only when its
  answer names this launch's socket.
- When the stop fails, horch asks `status` for the pid twice, because a pid
  can be given to another program once its process ends. SIGTERM goes only
  to a pid that both answers name with the same start time, and that
  started after the launch reserved its socket.
- horch sends SIGTERM, never SIGKILL: the daemon flushes its sessions on
  the way out, and a half-written session file is a resume that fails later
  in a pane nobody is watching.
- A pid of 0, or one that turns negative as a `pid_t`, is rejected: a kill
  on 0 or -1 targets a process group or every process.
- Residual risk: Prime reports no start time of its own, and takes the pid
  from `lsof`. A wrong SIGTERM needs a process that started after this
  launch, got the dead daemon's pid and holds this launch's private socket.
- `horch done` stops the daemon only after it closes the pane, and only
  when the close worked. herdr kills a closed pane's processes within about
  1 s, so the launcher's own stop often does not run, and a daemon ran on
  (live check X2). `horch done` itself runs under the daemon, so a stop
  before the close could end it.
- The launcher outlives the hangup of its pane. Closing a pane sends SIGHUP
  to horch and the Prime CLI, and the default action ended horch before it
  stopped the daemon (a daemon ran 6 h 44 min after `horch done`). The
  handler is a no-op and not SIG_IGN: an exec resets a handler, so the
  Prime CLI still ends on the hangup.
- Prime reports the pane's agent state to herdr itself and that cannot be
  turned off. horch only releases the pane's agent when the pane finishes,
  as a clean-up after a crash, with exactly the labels Prime's reporter
  uses. A release with another label does nothing.
- Prime launches pass only flags the installed Prime accepts
  ([ADR 0018](0018-harness-capabilities-record-what-each-cli-accepts.md)).
- A launch dir of the older Prime layout with a process listening is left
  running with its files: the current `prime-agent` cannot name or stop
  such a daemon.
