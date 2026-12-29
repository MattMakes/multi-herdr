# Harness live checks send only dummy prompts on the operator's logins

`scripts/live/harnesses.sh` checks the harness CLIs on the operator's Mac:
Antigravity (`agy`), OpenCode, Prime and pi. It spends a few small model
turns on the operator's own logins, and some of those services train on
input. So every prompt is dummy text in a scratch repo that holds 1 dummy
file, and these checks are never pointed at real project content. The gate
never runs the script. Its result table is `docs/live-checks/harnesses.md`.

The same rule holds for local state: a live check touches only what it
started. It runs Prime (`prime-agent`) as a scratch instance and scopes
every status and stop call to that instance, so it never sees or stops the
operator's own Prime daemons.

## Consequences

- Every harness runs with `ANTHROPIC_API_KEY` and the Google key variables
  unset. The Anthropic key is banned in this project. Any Google key moves
  agy off the operator's Google login onto API billing.
- agy's `settings.json` is inspected by key names and a count only. Its
  values are never printed: the file can hold credentials and the
  operator's trusted workspaces. Reading agy's conversation cache, which
  lists the operator's workspaces, needs an explicit opt-in variable.
- agy's TUI stops at a trust question in a new directory, so the first agy
  turn runs in print mode. agy stores trust per path, and the scratch repo
  is made at the same path each time, so after the operator answered the
  question once, the print-mode trust step cannot tell the 2 apart and is
  skipped.
- The roster check fails an agy teammate without an effort, whatever agy
  does with a bare model id, so a tier never depends on agy's default
  effort. The live step only records what agy does.
- A timing check gets a measured control run first. A fresh OpenCode TUI
  can take minutes to create its session on a loaded Mac, so the resume run
  gets the startup time of the control run plus a fixed window. A slow
  start then cannot make the "prompt ignored" check pass by timing.
- Prime's `status` and `shutdown` are scoped with `TMPDIR`, as the Prime
  harness does, and the scratch TUI runs on a socket in a scratch folder
  with no prompt and no model turn. `context.sh` stops only the daemon of
  its own run.
- The Prime steps of `context.sh` run only when the configured model is in
  `prime-agent model list`, which lists only the models that Prime can
  serve.
- pi and Prime are compacted through their RPC mode, because in `-p` mode
  they read `/compact` as an ordinary prompt.
