use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

use super::{done, Ctx};
use crate::cmd;

#[derive(Subcommand)]
pub(crate) enum MeasureCommand {
    /// Where the tokens went: every pane on this machine, from the telemetry
    /// event store. Runs one collector tick first when no collector is live.
    Usage {
        #[arg(long)]
        json: bool,
        /// Only events at or after this time (RFC 3339, or a date).
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        /// Only this project (its absolute path).
        #[arg(long, value_name = "PATH")]
        project: Option<String>,
        /// Group by teammate, phase, agent, project, plan or kind.
        #[arg(long, default_value = "teammate")]
        by: String,
        /// Only the last 5h, today, or the last 7d.
        #[arg(long)]
        window: Option<String>,
    },

    /// One local day of fleet runs, tasks and operator sessions, read from
    /// disk. Needs no running collector and writes no file.
    Journal {
        /// The local day to print. Default: today at the local offset.
        #[arg(long, value_name = "YYYY-MM-DD", value_parser = cmd::journal::parse_date)]
        date: Option<horch_core::clock::civil::NaiveDate>,
        /// Only this project: its path, or its folder name.
        #[arg(long, value_name = "PATH-OR-NAME")]
        project: Option<String>,
        #[arg(long)]
        json: bool,
        /// Print the day again every 5 seconds until interrupted.
        #[arg(long)]
        watch: bool,
    },

    /// Every agent harness horch can drive: binary, version, efforts,
    /// capabilities, the models the roster runs on it, and its usage pool.
    AgentList {
        #[arg(long)]
        json: bool,
        /// Skip the `--version` probe: run no harness binary.
        #[arg(long)]
        no_probe: bool,
    },

    /// The usage pools (claude, codex, opencode-zen, google, local) and their state.
    #[command(args_conflicts_with_subcommands = true)]
    Quota {
        #[command(subcommand)]
        command: Option<cmd::quotacmd::QuotaCommand>,
        #[arg(long)]
        json: bool,
        /// Probe now, when no collector is live and the reading is stale.
        #[arg(long)]
        refresh: bool,
    },

    /// What `horch spawn <teammate>` would do about usage limits right now:
    /// spawn it, substitute a fallback, or refuse. Spawns nothing.
    Route {
        teammate: String,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        exact: bool,
        #[arg(long)]
        force: bool,
    },

    /// The fleet telemetry collector and its web page. Prints the address
    /// and exits when a collector is already live.
    Telemetry {
        #[command(subcommand)]
        command: Option<TelemetrySub>,
        /// State root for a pane that does not inherit $HORCH_STATE_DIR.
        #[arg(long, value_name = "DIR", hide = true, global = true)]
        state_dir: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum TelemetrySub {
    /// Open the collector in its own herdr workspace, unless one is live.
    /// Never focuses, moves or splits an existing pane.
    Ensure,
    /// Print the address of the live telemetry web page. Exit 1 when no
    /// collector serves it.
    Url,
    /// Open the telemetry web page in the browser, and start the collector
    /// first when none is live.
    Open {
        /// Open the Run Board of this run.
        #[arg(long, value_name = "SLUG")]
        run: Option<String>,
        /// The Run Board mode to open. Needs --run.
        #[arg(long, value_enum, requires = "run")]
        mode: Option<cmd::telemetry::RunMode>,
        /// The Run Board board to open. Needs --run.
        #[arg(long, value_enum, requires = "run")]
        board: Option<cmd::telemetry::RunBoard>,
    },
    /// Run exactly one collector tick, with no HTTP server. Exit 2 when a
    /// live collector holds the lock.
    Collect {
        #[arg(long)]
        once: bool,
    },
}

impl MeasureCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            MeasureCommand::Usage {
                json,
                since,
                project,
                by,
                window,
            } => done(cmd::usagecmd::usage(
                ctx,
                cmd::usagecmd::UsageArgs {
                    json,
                    since,
                    project,
                    by,
                    window,
                },
            )),
            MeasureCommand::Journal {
                date,
                project,
                json,
                watch,
            } => done(cmd::journal::run(
                ctx,
                &cmd::journal::JournalArgs {
                    date,
                    project,
                    json,
                    watch,
                },
            )),
            MeasureCommand::AgentList { json, no_probe } => {
                done(cmd::agentlist::agent_list(ctx, json, no_probe))
            }
            MeasureCommand::Quota {
                command,
                json,
                refresh,
            } => done(cmd::quotacmd::run(ctx, command, json, refresh)),
            MeasureCommand::Route {
                teammate,
                json,
                exact,
                force,
            } => cmd::route::route(ctx, &teammate, json, exact, force),
            MeasureCommand::Telemetry { command, state_dir } => {
                telemetry_command(ctx, command, state_dir)
            }
        }
    }
}

fn telemetry_command(
    ctx: &mut Ctx,
    command: Option<TelemetrySub>,
    state_dir: Option<String>,
) -> Result<ExitCode> {
    if let Some(dir) = state_dir {
        ctx.paths.set_state_dir(dir);
    }
    use cmd::telemetry::TelemetryCommand as T;
    let command = match command {
        None => T::Run,
        Some(TelemetrySub::Ensure) => T::Ensure,
        Some(TelemetrySub::Url) => T::Url,
        Some(TelemetrySub::Open { run, mode, board }) => {
            T::Open(run.map(|run| cmd::telemetry::RunScreen { run, mode, board }))
        }
        Some(TelemetrySub::Collect { once: false }) => anyhow::bail!(
            "`horch telemetry collect` needs --once; the long-running \
             collector is plain `horch telemetry`"
        ),
        Some(TelemetrySub::Collect { once: true }) => T::CollectOnce,
    };
    cmd::telemetry::run(ctx, command)
}
