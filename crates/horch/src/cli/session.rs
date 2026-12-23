use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

use super::{done, joined, Ctx};
use crate::cmd;

#[derive(Subcommand)]
pub(crate) enum SessionCommand {
    /// Show the context of each live session of this project, with its
    /// threshold and its state. The orchestrator is first.
    Context {
        /// Show only the sessions over their threshold, asked to prepare, or
        /// with a lost compaction job.
        #[arg(long)]
        over: bool,
        /// Show the native window that each teammate gets when it starts here.
        #[arg(long)]
        windows: bool,
        /// Print every row as JSON: 1 object per session, unknown values
        /// null. Ignores --over; --windows wins.
        #[arg(long)]
        json: bool,
        /// Include sessions from every workspace of this project.
        #[arg(long)]
        all_workspaces: bool,
        /// Include only live sessions.
        #[arg(long)]
        live: bool,
        /// Include only this role.
        #[arg(long)]
        role: Option<String>,
    },

    /// Compact the context of a session in place. First ask it to write its
    /// handoff with --request. When it reports COMPACT-READY, run this
    /// command without --request.
    Compact {
        /// The registered role, for example sonnet-1 or orchestrator.
        role: String,
        /// Ask the session to write its handoff file. Nothing is compacted.
        #[arg(long, conflicts_with_all = ["force", "foreground", "timeout"])]
        request: bool,
        /// Skip the route check and the handoff check.
        #[arg(long)]
        force: bool,
        /// Run the compaction job in this process. horch compact starts it so.
        #[arg(long, hide = true)]
        foreground: bool,
        /// The maximum wait, in seconds, for the session to become idle.
        #[arg(long, value_name = "SECS")]
        timeout: Option<u64>,
    },

    /// Switch a read-only Codex pane (teammate permission_mode plan) to the
    /// fleet write profile and back. The orchestrator runs it. horch compact
    /// --request switches to write by itself, and the job switches back.
    Mode {
        /// The registered role of the Codex pane.
        role: String,
        /// write: the fleet_write profile (the state root, the project,
        /// and the task ledger folder when allowed). plan: Read Only,
        /// as the pane launched.
        #[arg(value_parser = ["write", "plan"])]
        mode: String,
        /// The maximum wait, in seconds, for the pane to be at its prompt.
        #[arg(long, value_name = "SECS")]
        timeout: Option<u64>,
    },

    /// Finish this worker: record a summary, report DONE, and close its pane.
    Done {
        /// Finish even when this record owns an open worktree claim.
        #[arg(long, value_name = "REASON")]
        unlanded: Option<String>,
        #[arg(required = true, trailing_var_arg = true)]
        summary: Vec<String>,
    },
}

impl SessionCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            SessionCommand::Context {
                over,
                windows,
                json,
                all_workspaces,
                live,
                role,
            } => cmd::context::context_filtered(
                ctx,
                over,
                windows,
                json,
                all_workspaces,
                live,
                role.as_deref(),
            ),
            SessionCommand::Compact {
                role,
                request,
                force,
                foreground,
                timeout,
            } => cmd::compact::compact(
                ctx,
                &cmd::compact::CompactArgs {
                    role,
                    request,
                    force,
                    foreground,
                    timeout,
                },
            ),
            SessionCommand::Mode {
                role,
                mode,
                timeout,
            } => mode_command(ctx, role, &mode, timeout),
            SessionCommand::Done { summary, unlanded } => {
                done(done_command(ctx, &joined(&summary), unlanded.as_deref()))
            }
        }
    }
}

fn mode_command(ctx: &mut Ctx, role: String, mode: &str, timeout: Option<u64>) -> Result<ExitCode> {
    let mode = horch_core::harness::codex::PaneMode::parse(mode)
        .ok_or_else(|| anyhow::anyhow!("mode is write or plan"))?;
    cmd::mode::mode(
        ctx,
        &cmd::mode::ModeArgs {
            role,
            mode,
            timeout,
        },
    )
}

fn done_command(ctx: &mut Ctx, summary: &str, unlanded: Option<&str>) -> Result<()> {
    cmd::messaging::done(ctx, summary, unlanded)
}
