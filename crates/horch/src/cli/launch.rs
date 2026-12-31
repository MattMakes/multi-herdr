use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

use super::{done, Ctx};
use crate::cmd;

#[derive(Subcommand)]
pub(crate) enum LaunchCommand {
    /// Run the worker-report channel relay.
    #[command(hide = true)]
    Channel {
        #[command(subcommand)]
        command: ChannelSubcommand,
    },

    /// Deliver durable worker mail.
    #[command(hide = true)]
    Mail {
        #[command(subcommand)]
        command: MailSubcommand,
    },

    /// Launch the herdr-fleet workspace: ONE orchestrator pane, which spawns
    /// exactly the workers the work needs, with a per-project session ledger.
    /// `horch fleet stop` records a deliberate stop: no orchestrator respawn.
    #[command(args_conflicts_with_subcommands = true)]
    Fleet {
        #[command(subcommand)]
        action: Option<FleetAction>,
        /// Who orchestrates, by model: `opus` (the default; also `cc`/`claude`)
        /// or `fable` for Claude Code, `astra` (also `codex`) or `sol` for
        /// Codex, or `auto`: Opus or Sol, whichever usage pool can serve it.
        /// Only the orchestrator pane changes; all of them spawn workers from
        /// the same roster.
        #[arg(value_name = "FLAVOR")]
        flavor: Option<cmd::recipes::FleetFlavor>,
        /// Project directory the fleet works in. Defaults to the current directory.
        #[arg(long)]
        cwd: Option<String>,
        /// Do not install a newer multi-herdr release or update the agent
        /// CLIs before the first pane starts. `HORCH_NO_UPDATE=1` does the same.
        #[arg(long)]
        no_update: bool,
        /// Select an earlier orchestrator session, or give its ID to resume directly.
        /// Put FLAVOR before --resume when selecting a session.
        #[arg(long, value_name = "SESSION_ID", num_args = 0..=1, default_missing_value = "")]
        resume: Option<String>,
        /// Show orchestrator sessions from every project on this computer.
        #[arg(long)]
        all: bool,
        /// How much each task is verified before it lands; the default for
        /// the run the orchestrator creates. Every profile runs the check and
        /// comment-sweep (a comment-remover worker deletes the comments the
        /// task added). `full` adds AI code review (code-sweep),
        /// complexity-sweep and recheck. `light` (the default) adds
        /// complexity-sweep, no AI reviewers. `minimal` adds nothing.
        #[arg(long, value_name = "PROFILE", env = "HORCH_VERIFY")]
        verify: Option<horch_core::taskledger::model::VerifyProfile>,
        /// Let horch merge the pull request of a run when every merge check
        /// passes. Off by default: you merge it yourself. WARNING: a merge to
        /// `main` with a `CHANGELOG.md` line publishes a release.
        #[arg(long, env = "HORCH_AUTO_MERGE", value_parser = clap::builder::BoolishValueParser::new())]
        auto_merge: bool,
        /// How horch merges the pull request of a run. Used only with
        /// `--auto-merge`.
        #[arg(
            long,
            value_name = "METHOD",
            env = "HORCH_MERGE_METHOD",
            value_enum,
            default_value_t
        )]
        merge_method: cmd::recipes::MergeMethod,
    },

    /// Launch the fixed 5-pane orchestration workspace: 1 orchestrator (Fable) +
    /// 2x Sonnet, 1x Opus, 1x Codex, wired for two-way messaging.
    Orchestration {
        /// Project directory. Defaults to the current directory.
        #[arg(long)]
        cwd: Option<String>,
        /// Do not install a newer multi-herdr release or update the agent
        /// CLIs before the first pane starts. `HORCH_NO_UPDATE=1` does the same.
        #[arg(long)]
        no_update: bool,
    },

    /// Run the update command of each installed agent CLI. `horch fleet`
    /// does this before its first pane starts.
    #[command(long_about = "Run the update command of each installed agent CLI: \
                            claude update, codex update, opencode upgrade, agy update, \
                            pi update --self, prime-agent update. With no NAME, all 6 \
                            agent CLIs update at the same time. Exits 1 when 1 updater \
                            fails or times out (HORCH_UPDATE_TIMEOUT_MS, default 180000).\n\n\
                            herdr is never in the default list. `horch update herdr` \
                            runs `herdr update` attached to this terminal: it can stop \
                            the herdr server, and that closes every pane.")]
    Update {
        /// What to update: claude, codex, opencode, antigravity, pi, prime
        /// or herdr. Defaults to the 6 agent CLIs.
        #[arg(value_name = "NAME", value_parser = clap::builder::PossibleValuesParser::new(cmd::update::NAMES))]
        names: Vec<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ChannelSubcommand {
    /// Serve the relay as an MCP stdio server.
    Serve {
        #[arg(long, value_parser = |s: &str| s.parse::<horch_core::harness::HarnessKind>())]
        agent: horch_core::harness::HarnessKind,
    },
}

#[derive(Subcommand)]
pub(crate) enum FleetAction {
    /// Record a deliberate stop of the orchestrator of each active run of
    /// the project. The watchdog then does not respawn it.
    Stop {
        /// Project directory. Defaults to the current directory.
        #[arg(long)]
        cwd: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum MailSubcommand {
    /// Redeliver pending mail until it is acknowledged.
    Courier {
        #[arg(long)]
        workspace: String,
    },
}

impl LaunchCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            LaunchCommand::Channel { command } => match command {
                ChannelSubcommand::Serve { agent } => done(cmd::channel::serve(ctx, agent)),
            },
            LaunchCommand::Mail { command } => match command {
                MailSubcommand::Courier { workspace } => done(cmd::mail::courier(ctx, &workspace)),
            },
            LaunchCommand::Fleet {
                action: Some(FleetAction::Stop { cwd }),
                ..
            } => cmd::recipes::fleet_stop(ctx, cwd.as_deref()),
            LaunchCommand::Fleet {
                action: None,
                cwd,
                flavor,
                no_update,
                resume,
                all,
                verify,
                auto_merge,
                merge_method,
            } => done(cmd::recipes::fleet_with(
                ctx,
                cwd.as_deref(),
                flavor.unwrap_or_default(),
                &cmd::recipes::FleetOptions {
                    no_update,
                    all,
                    explicit_flavor: flavor.is_some(),
                    verify,
                    auto_merge: auto_merge.then_some(merge_method),
                    ..Default::default()
                }
                .with_resume(resume),
            )),
            LaunchCommand::Orchestration { cwd, no_update } => {
                done(cmd::recipes::orchestration(ctx, cwd.as_deref(), no_update))
            }
            LaunchCommand::Update { names } => cmd::update::update(ctx, &names),
        }
    }
}
