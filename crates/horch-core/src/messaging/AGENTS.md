# messaging

## Purpose

How the orchestrator and the workers talk: the worker brief, the mailbox, durable mail and its courier, the channel relay, and the delivery of a line into a pane.

## Ownership

- `brief.rs`: the worker brief
- `mailbox.rs`, `mail.rs`: the mailbox and durable mail
- `post.rs`: the send path. `send`, `answer` and `queue` are the only entries. They hold the `[role]` tag, the durable queue, the relay before the pane, the push budget, the start of the courier and the `events` row
- `delivery.rs`, `message.rs`, `report.rs`: message forms and delivery
- `channel.rs`: the channel relay
- `broker.rs`: the broker socket of a sandboxed Claude pane with `horch_access: full` ([ADR 0275](../../../../docs/adr/0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md)): its `horch` commands and each ledger git write: worktree, commit, land, group close and clean copy. `Broker` says how a finish reaches it: `Socket` in the pane, `Here` in a parent that works for its pane (`HORCH_BROKER_PARENT` names the socket). A `horch` command that the parent runs, and each program that a finish starts, gets no variable of `PANE_ENV` from the pane
- `broker/commands.rs`: the `horch` commands that the parent of such a pane runs for it. `COMMANDS` is the closed list of commands, options and file arguments. The command gets the environment of the brief and nothing from the pane, and a file comes as text of at most 1 MiB. A test pins the list to `teammates/_base/codex-execpolicy.md`: change both together. `spawn` works only for a teammate with a `spawn_only` list (`Commands::may_spawn`). A pane with no ledger task gets the socket too, and `PaneExecutor` refuses each git request of it. `ledger finish` is in the list, so `PaneExecutor` refuses the socket verbs that only a finish needs: the pane cannot state the result of its own check
- `private.rs`: the checks and writes for private per-workspace dirs
- The CLI side is `crates/horch/src/cmd/messaging.rs`, `messaging/done.rs`, `mail.rs` and `channel.rs`

## Local Contracts

- A worker cannot forge the role its messages carry ([ADR 0051](../../../../docs/adr/0051-a-worker-cannot-forge-the-role-its-messages-carry.md))
- A message is typed into a pane, and a push is never a receipt ([ADR 0154](../../../../docs/adr/0154-messages-are-typed-into-panes-and-a-push-is-never-a-receipt.md))
- An undelivered line waits as durable mail for a courier ([ADR 0161](../../../../docs/adr/0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md))
- Mail is enqueued in order and at most once per key ([ADR 0056](../../../../docs/adr/0056-mail-is-enqueued-durably-in-order-and-at-most-once.md))
- 1 courier runs per workspace, and `start_courier` starts none while another courier holds the lock ([ADR 0161](../../../../docs/adr/0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md))
- A courier that reaches no pane and no relay releases its lock between its rounds. The supervisor of a worker starts a courier for mail whose push failed (`mail::watch_missed`) ([ADR 0161](../../../../docs/adr/0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md))
- A courier ends when its lock file is deleted or replaced. A test that sends a line and wants no courier holds the lock with `Mail::lock_courier` ([ADR 0161](../../../../docs/adr/0161-undelivered-lines-wait-as-durable-mail-for-a-courier.md))
- Courier redelivery is bounded and never floods the orchestrator ([ADR 0143](../../../../docs/adr/0143-courier-redelivery-is-bounded-and-never-floods-the-orchestrator.md))
- Orchestrator mail goes through the channel relay while the relay is live ([ADR 0133](../../../../docs/adr/0133-orchestrator-mail-goes-through-the-channel-relay-while-it-is-live.md))
- Relay channel socket I/O is bounded by 1 deadline per request ([ADR 0058](../../../../docs/adr/0058-relay-channel-socket-io-is-bounded-by-one-deadline.md))
- Every message of an active run writes 1 `events` row. A caller that already wrote its own row sends a `post::Line` with `event: EventBy::Caller`
- Messaging state lives in private per-workspace dirs under the state root ([ADR 0057](../../../../docs/adr/0057-messaging-state-lives-in-private-per-workspace-dirs.md))
- A worker starts only with the brief that its `horch spawn` wrote ([ADR 0273](../../../../docs/adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)). Read a brief for a launch with `Mailbox::read_spawned_brief`, and later with `Mailbox::recorded_brief`, which checks it against the session record ([ADR 0273](../../../../docs/adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md))
- The pane of a role is the pane in its live session record. The `<role>.id` file gives the pane only for a role without a record
- A Unix socket path stays under the macOS limit of 104 bytes ([ADR 0013](../../../../docs/adr/0013-unix-socket-paths-stay-under-the-macos-104-byte-limit.md))
- `codex queue`, which delivers a message to a Codex worker, runs without `ANTHROPIC_API_KEY`: `channel.rs` calls `runtime::process::scrub_child_env` (`mut_09_codex_queue_removes_the_anthropic_key`)
- Text reaches a running agent only through `herdr agent prompt` ([ADR 0117](../../../../docs/adr/0117-text-reaches-a-running-agent-only-through-herdr-agent-prompt.md))

## Work Guidance

## Verification

- `cargo test -p horch-core --lib messaging::` and `cargo test -p horch-core --test all messaging::`
- After `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all -- messaging:: mail:: channel:: relay_first_delivery:: tell_grace::`
- With a herdr server: `horch smoke messaging`

## Child KEYS Index

- None
