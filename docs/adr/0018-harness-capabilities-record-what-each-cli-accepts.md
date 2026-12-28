# Harness capabilities record what each CLI accepts

`Capabilities` in `crates/horch-core/src/harness/capabilities.rs` holds, per
harness, which flags and features its CLI really supports, and horch uses a
feature only where the harness's entry allows it. A flag a CLI does not
know makes the launch fail or is swallowed silently, and a feature a CLI
cannot scope to 1 pane would leak shared state into it. Code outside the
adapters reads a capability and never asks which harness it has, so a new
harness or a CLI upgrade changes 1 entry and 1 adapter file.

How horch asks a harness to compact, and how it tells that a compaction
failed, is data in the same place (`CompactionCaps`). Each harness types
and reports `/compact` differently, so the compaction job reads the command
form, the number of sends and the failure lines from the capabilities. The
failure lines are substrings that the harness prints in its pane, taken
from each installed CLI, and they must be checked again when a harness is
upgraded.

## Consequences

- For codex and OpenCode `/compact` goes alone: any text after it on the
  line becomes a new prompt to the model, so horch never appends compaction
  instructions there.
- Where a busy harness queues the command, horch sends it once. Sending
  again would queue a second compaction. A busy rejection is not a failure
  line, because the job sends again.
- A pi worker loads only horch's compaction extension and discovers nothing
  else: a fleet worker with 1 narrow job should not inherit a project's
  extensions or the operator's skills. The operator's `~/.pi/agent` is not
  read or written.
- The Rust build of Prime Agent (0.10.0) has no extension loader and
  refuses the extension and tool selection flags with "Unknown option" and
  exit 1. Only pi gets those flags, and the roster check rejects `tools:`
  and `disallowed_tools` on a Prime teammate.
- OpenCode calls reasoning effort a model "variant", and its TUI swallows
  `--variant` silently (OpenCode 1.18.2). The level goes in the
  `OPENCODE_CONFIG_CONTENT` overlay as the variant of `build`, the agent
  the TUI starts in. The free-tier models report no variants, so an effort
  there would silently do nothing, and they take none.
- An OpenCode worker passes `--auto`, or it stops on the first permission
  prompt in a pane nobody is watching.
- OpenCode opens `--session <id>` and ignores `--prompt` beside it
  (1.18.34, `docs/live-checks/harnesses.md`). So a resume carries no
  `--prompt`, and horch types the prompt into the pane once the agent is
  idle. The typed prompt is the 1 delivery path, so a later OpenCode that
  honours the flag cannot deliver the task twice.
- The Antigravity CLI exposes no skills
  ([ADR 0031](0031-antigravity-launches-stay-on-the-operator-google-login.md)).
