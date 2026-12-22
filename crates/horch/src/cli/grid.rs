use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

use super::{done, Ctx};
use crate::cmd;

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum GridCommand {
    /// Report the worker grid of every tab in the workspace.
    Layout {
        #[arg(long, value_name = "ID")]
        pane: Option<String>,
        #[arg(long, value_name = "ID")]
        workspace: Option<String>,
    },

    /// Rearrange every worker into the fleet grid: the orchestrator alone in its
    /// tab, and 6 workers per worker tab in 2 rows and 3 columns.
    ///
    /// `horch spawn` and `horch done` do this themselves, so run it by hand only
    /// after you have moved panes around or if the grid looks wrong.
    Tile {
        /// Print the moves it would make and the grid they produce, and change
        /// nothing.
        #[arg(long)]
        plan: bool,
        #[arg(long, value_name = "ID")]
        pane: Option<String>,
        #[arg(long, value_name = "ID")]
        workspace: Option<String>,
        /// Wait this long before reading the workspace. `horch done` uses it to
        /// let its own pane finish closing before the grid is measured.
        #[arg(long, value_name = "MS", default_value_t = 0, hide = true)]
        settle_ms: u64,
    },

    /// Make every worker column the same width.
    ///
    /// `horch layout` compares the two rows' exact pane edges, so drifted columns
    /// read as ragged and it advises a split that makes the grid worse. Spawning
    /// and `horch done` do this automatically; run it by hand to repair a grid
    /// that was resized or dragged.
    Balance {
        #[arg(long, value_name = "ID")]
        pane: Option<String>,
        #[arg(long, value_name = "ID")]
        workspace: Option<String>,
        /// Print the resizes that would run, without touching the layout.
        #[arg(long)]
        dry_run: bool,
        /// Wait this long before reading the layout. `horch done` uses it to let
        /// its own pane finish closing before the grid is measured.
        #[arg(long, value_name = "MS", default_value_t = 0, hide = true)]
        settle_ms: u64,
    },

    /// The task ledger: queue tasks, claim them, finish them, and read the
    /// board. `horch ledger legacy` holds the old session-ledger plumbing.
    Ledger {
        #[command(subcommand)]
        command: cmd::taskledger::LedgerCommand,
    },

    /// Inspect the integrated skill catalog and estimated context cost.
    Skills {
        #[command(subcommand)]
        command: Option<cmd::skillscmd::SkillsCommand>,
        #[arg(long)]
        phase: Option<horch_core::roster::Phase>,
        /// Emit machine-readable JSON (also the default catalog format).
        #[arg(long)]
        json: bool,
    },

    /// Language rules: the rule stores, what applies to a file, and the text a teammate gets.
    Rules {
        #[command(subcommand)]
        command: cmd::rulescmd::RulesCommand,
    },

    /// The installed marketplace skills under
    /// `${XDG_DATA_HOME:-~/.local/share}/horch/`.
    Marketplace {
        #[command(subcommand)]
        command: cmd::marketplacecmd::MarketplaceCommand,
    },
}

impl GridCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            GridCommand::Layout { pane, workspace } => done(cmd::layoutcmd::layout(
                ctx,
                pane.as_deref(),
                workspace.as_deref(),
            )),
            GridCommand::Tile {
                plan,
                pane,
                workspace,
                settle_ms,
            } => done(cmd::tilecmd::tile(
                ctx,
                pane.as_deref(),
                workspace.as_deref(),
                plan,
                settle_ms,
            )),
            GridCommand::Balance {
                pane,
                workspace,
                dry_run,
                settle_ms,
            } => done(cmd::balancecmd::balance(
                ctx,
                pane.as_deref(),
                workspace.as_deref(),
                dry_run,
                settle_ms,
            )),
            GridCommand::Ledger { command } => cmd::taskledger::run(ctx, command),
            GridCommand::Skills {
                command,
                phase,
                json,
            } => cmd::skillscmd::run(ctx, command, phase, json),
            GridCommand::Rules { command } => cmd::rulescmd::run(ctx, command),
            GridCommand::Marketplace { command } => cmd::marketplacecmd::run(ctx, command),
        }
    }
}
