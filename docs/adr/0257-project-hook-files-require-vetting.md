# Project hook files require vetting

A Codex pane never gets `--dangerously-bypass-hook-trust`. That flag runs each
hook that Codex finds, so a repository with a `.codex/hooks.json` could run its
own commands in a fleet pane, outside the sandbox and with no approval. Without
the flag, the Codex TUI stops at a trust prompt that no one in a fleet pane
answers. So horch vets the hooks before each launch: `vet_hooks` in
`crates/horch-core/src/harness/codex_hooks.rs` starts `codex app-server` with
the `CODEX_HOME`, the folder and the config options of the pane, asks for
`hooks/list`, and answers the trust question of each hook with 1
`-c hooks.state={...}` argument.

A hook runs when Codex already trusts it, when horch declared it with that
exact command, or when it is a user hook whose hash the operator approved in
their own `config.toml`. Each other hook gets its current hash and
`enabled = false`, which stops both the hook and the prompt. The pane prints 1
line for each file with a skipped hook. When the listing fails or takes more
than 30 s, the pane starts with `features.hooks=false` and prints the cause.

## Consequences

- The operator approves a hook in Codex and not in horch: they start `codex` in
  the folder and review the hook. The key of a hook holds the absolute path of
  its file, so an approval of a project hook in 1 checkout does not apply in a
  worktree.
- A plugin hook of the operator is skipped until the operator reviews it in
  Codex. A review of an earlier version does not count, because the hash
  changes.
- The `currentHash` of a plugin hook has 2 parts, `<definition>/<content>`.
  Codex reads them from 2 keys, `trusted_hash` and `trusted_content_hash`. With
  only 1 key the hook stays `modified` and the TUI shows the prompt (measured
  with codex-cli 0.177.3).
- The hash of a user hook covers its definition and not the script that it
  calls. A change to that script needs no new review.
- A hook file that changes between the listing and the start of the TUI has a
  new hash. Codex then shows the prompt and does not run the hook. The pane
  waits, but it does not run an unapproved command.
- `codex app-server` refuses `--profile`. A teammate with a profile in its
  `args` gets a pane with all hooks off. No built-in teammate has one.
- When the folder or a folder above it has a `.codex/config.toml` that is not
  the operator's own, horch first asks `codex app-server` for its keys. Codex
  does not start when there is no answer: the file can hold an MCP server or a
  shell setting that runs a command.
- Codex does not start when a project folder that it loads has a file in
  `.codex/rules/`. Such rules say which commands run outside the sandbox, and
  only horch decides that (ADR 0142). `config/read` names each folder that
  Codex loads, so rules of the main checkout do not stop a pane in a worktree.
- horch reads the project config and the list of rules again after the listing
  of the hooks. A difference stops the launch. A change after that second read
  is not seen: horch then still asks Codex for its models and starts the TUI.
- A Codex launch takes longer by 1 start of `codex app-server`. On a machine
  with a load average of about 70, 1 answer took more than 5 s, so the limit is
  30 s. The wait ends at once when Codex answers or exits. With the 20 s limit of
  `config/read`, the 2 checks take at most 50 s. That is inside the 120 s that
  the watchdog gives a worker to start (`LAUNCH_GRACE_S`). When the 30 s pass,
  that pane has no hooks.
- The roster check refuses the bypass flag, `hooks.state`, `features.hooks`, and
  `--enable hooks` or `--disable hooks` in the `args` of a teammate, because
  `--enable hooks` wins over `-c features.hooks=false`. A launch also drops the
  flag from a teammate file that was not checked.
- horch prints the lines before the TUI opens its alternate screen, so the TUI
  covers them until it exits.
