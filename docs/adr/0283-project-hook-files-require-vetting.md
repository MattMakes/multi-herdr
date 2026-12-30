# Project hook files require vetting

A Codex pane never gets `--dangerously-bypass-hook-trust`. That flag runs each
hook that Codex finds, so a repository with a `.codex/hooks.json` could run its
own commands in a fleet pane, outside the sandbox and with no approval. Without
the flag, the Codex TUI stops at a trust prompt that no one in a fleet pane
answers. So horch lists the hooks with `codex app-server` before each launch
(`crates/horch-core/src/harness/codex_hooks.rs`) and answers the trust question
of each hook on the command line.

A hook runs when Codex already trusts it, when horch declared it with that
exact command, or when it is a user hook whose hash the operator approved in
their own `config.toml`. Each other hook is disabled, which stops the hook and
the prompt, and the pane names its file. When the listing fails, the pane starts
with all hooks off.

## Consequences

- The operator approves a hook in Codex and not in horch. The key of a hook
  holds the absolute path of its file, so an approval in 1 checkout does not
  apply in a worktree.
- A plugin hook has 2 hashes, `trusted_hash` and `trusted_content_hash`. With
  only 1 of them the TUI still shows the prompt (codex-cli 0.177.3).
- The hash of a user hook covers its definition and not the script that it
  calls. A change to that script needs no new review.
- A hook file that changes after the listing has a new hash. Codex then shows
  the prompt: the pane waits, but it runs no unapproved command.
- `codex app-server` refuses `--profile`, so a teammate with a profile gets a
  pane with all hooks off.
- Codex does not start when horch cannot read a `.codex/config.toml` of the
  project, because that file can hold an MCP server or a shell setting that runs
  a command. It also does not start when a project folder that it loads has a
  file in `.codex/rules/`: such rules say which commands run outside the
  sandbox, and only horch decides that
  ([ADR 0142](0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md)).
- horch reads the project config and the rules again after the listing, and a
  difference stops the launch. A change after that second read is not seen.
- The limits of the 2 checks together are shorter than the time that the
  watchdog gives a worker to start. A shorter limit failed on a loaded machine.
- The roster check refuses the bypass flag and each setting that turns hooks on
  or off in the `args` of a teammate, because `--enable hooks` wins over
  `features.hooks=false`.
