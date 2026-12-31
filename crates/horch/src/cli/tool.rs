use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::digest::Digest;

use super::{done, Ctx};
use crate::cmd;

#[derive(Subcommand)]
pub(crate) enum ToolCommand {
    /// Check that herdr is installed and its server is reachable.
    Doctor {
        /// Remove the stale state that doctor counts: spool files, sockets,
        /// registries and mail of gone workspaces, finished bundles and codex
        /// homes, dead temp files, and working records of closed panes.
        #[arg(long)]
        clean: bool,
    },

    /// Copy this binary somewhere on your PATH.
    Install {
        /// Install directory. Defaults to ~/.local/bin (%LOCALAPPDATA%\Programs\horch on Windows).
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
    },

    /// Install the latest multi-herdr release over this horch.
    #[command(
        long_about = "Look up the latest multi-herdr release on GitHub. When it is \
                            newer than this horch, download the archive for this machine, \
                            verify it against the release's SHA256SUMS, and run its \
                            `horch install --dir <dir of this horch>`. A source build \
                            (under a cargo target dir) is refused: update it with \
                            `git pull` and `just install`."
    )]
    SelfUpdate {
        /// Only say whether a newer release is out. Exits 0 either way.
        #[arg(long)]
        check: bool,
    },

    /// Review a spec or a ticket map on a local web page: walk its steps,
    /// add notes and directions, ask the orchestrator questions, submit a
    /// verdict, write the notes file, and tell the orchestrator.
    #[command(
        override_usage = "horch review <FILE> [--slug <SLUG>] [--target <spec|map>] [--no-open] [--port <PORT>]\n       horch review check <FILE>\n       horch review answer <ID> <TEXT> [--slug <SLUG>] [--target <spec|map>]",
        args_conflicts_with_subcommands = true,
        subcommand_negates_reqs = true
    )]
    Review(cmd::review::ReviewArgs),

    #[command(about = "Manage the shared headless Chrome for this fleet")]
    Browser {
        #[command(subcommand)]
        command: cmd::browser::BrowserCommand,
    },

    /// Plannable workflows: list them, and turn 1 into a ticket map.
    Workflow {
        #[command(subcommand)]
        command: cmd::workflow::WorkflowCommand,
    },

    /// Checks before and after an action of a worker: list them, and turn 1
    /// off or on.
    Hook {
        #[command(subcommand)]
        command: cmd::hookcmd::HookCommand,
    },

    /// Opt in or out of the journal hooks in the operator's own harness
    /// sessions, which the journal shows as operator sessions.
    Hooks {
        #[command(subcommand)]
        command: cmd::hooks::HooksCommand,
    },

    /// Self-verifying checks of the machinery. Run these after installing.
    Smoke {
        #[command(subcommand)]
        command: cmd::smoke::SmokeCommand,
    },

    /// Run a worker agent in the current pane. Used by `horch spawn`.
    #[command(hide = true)]
    Worker {
        role: String,
        /// The digest of the brief that `horch spawn` wrote for this pane.
        #[arg(long, value_name = "DIGEST")]
        brief: Option<Digest>,
    },

    /// Turn the current pane into an orchestrator or a fixed-recipe worker.
    /// Used by `horch fleet` and `horch orchestration`.
    #[command(hide = true)]
    PaneLaunch {
        #[arg(long)]
        role: String,
        #[arg(long)]
        kind: cmd::recipes::PaneKind,
        /// Model alias, required for claude panes.
        #[arg(long)]
        model: Option<String>,
        /// Roster directory. Passed explicitly because a herdr pane is a fresh
        /// shell and does not inherit $HORCH_TEAMMATES_DIR.
        #[arg(long, value_name = "DIR")]
        teammates_dir: Option<String>,
        /// The orchestrator's ledger record, written by `horch fleet`.
        #[arg(long, value_name = "ID")]
        record_id: Option<String>,
        /// The session id `horch fleet` minted for a claude orchestrator.
        #[arg(long, value_name = "ID")]
        session_id: Option<String>,
        /// Resume `--session-id` rather than start it fresh.
        #[arg(long, requires = "session_id")]
        resume: bool,
        /// The state root, for a pane that does not inherit $HORCH_STATE_DIR.
        #[arg(long, value_name = "DIR")]
        state_dir: Option<String>,
    },

    /// Register the current pane under a role. Used by the smoke checks.
    #[command(hide = true)]
    Register { role: String },
    #[command(hide = true)]
    ClosePane { pane: String },
}

impl ToolCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            ToolCommand::Doctor { clean } => done(cmd::doctor::doctor(ctx, clean)),
            ToolCommand::Install { dir } => cmd::install::install(ctx, dir.as_deref()),
            ToolCommand::SelfUpdate { check } => cmd::selfupdate::self_update(ctx, check),
            ToolCommand::Review(args) => cmd::review::review(ctx, &args),
            ToolCommand::Browser { command } => cmd::browser::run(ctx, command),
            ToolCommand::Workflow { command } => cmd::workflow::run(ctx, command),
            ToolCommand::Hook { command } => cmd::hookcmd::run(ctx, command),
            ToolCommand::Hooks { command } => cmd::hooks::run(ctx, command),
            ToolCommand::Smoke { command } => cmd::smoke::run(ctx, command),
            ToolCommand::Worker { role, brief } => cmd::worker::worker(ctx, &role, brief),
            ToolCommand::PaneLaunch {
                role,
                kind,
                model,
                teammates_dir,
                record_id,
                session_id,
                resume,
                state_dir,
            } => cmd::recipes::pane_launch(
                ctx,
                &role,
                kind,
                model.as_deref(),
                teammates_dir.as_deref(),
                cmd::recipes::PaneIdentity {
                    record_id,
                    session_id,
                    resume,
                    state_dir,
                },
            ),
            ToolCommand::Register { role } => done(cmd::messaging::register(ctx, &role)),
            ToolCommand::ClosePane { pane } => done(cmd::messaging::close_pane(ctx, &pane)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{cmd, Cli};
    use clap::Parser;

    #[test]
    fn review_takes_a_file_or_the_check_and_answer_subcommands() {
        for argv in [
            vec!["horch", "review", "ai_docs/plans/x/spec.md"],
            vec!["horch", "review", "x.md", "--slug", "s", "--target", "map"],
            vec!["horch", "review", "x.md", "--no-open", "--port", "0"],
            vec!["horch", "review", "check", "x.md"],
            vec!["horch", "review", "answer", "q1", "Because."],
            vec![
                "horch", "review", "answer", "q1", "Yes", "--slug", "s", "--target", "spec",
            ],
        ] {
            let parsed = Cli::try_parse_from(&argv);
            assert!(parsed.is_ok(), "{argv:?}: {:?}", parsed.err());
        }
        for argv in [
            vec!["horch", "review"],
            vec!["horch", "review", "check"],
            vec!["horch", "review", "answer", "q1"],
            vec!["horch", "review", "answer", "q1", "t", "--target", "doc"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_err(), "{argv:?}");
        }
    }

    #[test]
    fn pane_launch_resume_needs_a_session_id() {
        let base = ["horch", "pane-launch", "--role", "orchestrator", "--kind"];
        let kind = cmd::recipes::PaneKind::FleetOrchestrator.as_str();
        let with_id = [&base[..], &[kind, "--session-id", "s-1", "--resume"]].concat();
        assert!(Cli::try_parse_from(with_id).is_ok());
        let without = [&base[..], &[kind, "--resume"]].concat();
        assert!(Cli::try_parse_from(without).is_err());
    }
}
