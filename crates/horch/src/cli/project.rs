use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::execution::TilingMode;
use horch_core::workspace::model::Direction;

use super::{done, Ctx};
use crate::{cmd, output};

#[derive(Subcommand)]
pub(crate) enum ProjectCommand {
    /// Create, land, or inspect worker worktrees.
    Worktree {
        #[command(subcommand)]
        command: WorktreeSubcommand,
    },

    /// Read the project session ledger. Do this before spawning.
    Sessions {
        /// Print the raw ledger JSON instead of the readable summary.
        #[arg(long)]
        json: bool,
        /// Also list competition candidates and judges from older ledgers.
        #[arg(long)]
        all: bool,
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

    /// Inspect, validate, or scaffold the roster in `teammates/`.
    Teammates {
        #[command(subcommand)]
        command: Option<cmd::teammatescmd::TeammatesCommand>,
        /// Machine-readable dump of every loaded teammate.
        #[arg(long)]
        json: bool,
        /// Validate instead of listing. Exits non-zero when something is wrong.
        #[arg(long)]
        check: bool,
        /// One row per teammate: harness, model, effort, phase, expected
        /// skills, price. The "what is configured" half of retuning; `horch
        /// cost` is the "what it cost" half. Combine with --json.
        #[arg(long)]
        matrix: bool,
        /// Scaffold `<NAME>.md` from `_template.md`.
        #[arg(long, value_name = "NAME")]
        new: Option<String>,
        /// Directory for --new. Defaults to $HORCH_TEAMMATES_DIR.
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
    },

    /// Spend telemetry: what this project's fleet cost, per worker, read
    /// from each harness's transcripts; plus which expected skills each
    /// worker never loaded.
    ///
    /// Informational: spend telemetry to see where tokens go; not an input to
    /// routing, model or teammate choice.
    ///
    /// With no filter, writes 3 reports for the windows that end now (30d,
    /// 7d, 24h) to `<dir>/<YYYY_MM_DD_HHMMSS>_30d.json`, `_7d.json` and
    /// `_24h.json`, and prints a JSON summary. A window counts each call by
    /// its own time, not by when its session started. With --since, --record
    /// or --session: 1 report on stdout, and a file only with --dir. Sessions
    /// that cannot be priced are listed, never zeroed.
    Cost {
        /// Accepted for old callers; JSON is the default.
        #[arg(long, conflicts_with = "text")]
        json: bool,
        /// Print the human tables instead of JSON. The files are still written.
        #[arg(long)]
        text: bool,
        /// Where the report files go. Default: <project>/ai_docs/reports/cost.
        #[arg(long, value_name = "PATH")]
        dir: Option<String>,
        /// Add a what-if column: the same tokens at this model's prices.
        #[arg(long, value_name = "MODEL")]
        reprice: Option<String>,
        /// JSON file of per-MTok prices to use over the built-in table:
        /// {"<model>": {"input": 4, "output": 20, "cache_read": 0.2}}.
        #[arg(long, value_name = "FILE")]
        pricing: Option<String>,
        /// Only calls at or after this time (RFC 3339 or a date such as
        /// 2026-09-24, UTC), as `horch usage --since` counts them.
        #[arg(long, value_name = "TIMESTAMP")]
        since: Option<String>,
        /// Only this record or session id. Repeatable.
        #[arg(long = "record", value_name = "ID")]
        records: Vec<String>,
        /// Also price a session outside the ledger, e.g. the orchestrator's:
        /// `claude:<session-id>`. Repeatable.
        #[arg(long = "session", value_name = "AGENT:ID")]
        sessions: Vec<String>,
    },

    /// Create a pane running a worker agent, fresh or resuming a ledger session.
    ///
    /// Prints the new pane id on stdout so callers can chain splits.
    /// A worker gets its work from the task ledger: queue it with
    /// `horch ledger task` or `horch ledger add`. Task text is refused.
    #[command(override_usage = "horch spawn <TEAMMATE>\n       \
                                horch spawn --resume <ID>")]
    Spawn {
        /// `<teammate>`, or nothing when using --resume.
        #[arg(value_name = "TEAMMATE")]
        args: Vec<String>,
        /// Resume a previous session by session or record id.
        #[arg(long, value_name = "ID")]
        resume: Option<String>,
        /// Select research, plan, implementation, or validation skills.
        #[arg(long)]
        phase: Option<horch_core::roster::Phase>,
        /// Override the teammate's effort for this one spawn (claude: low..max;
        /// codex: none..max; pi/prime: off..max). Validated per agent. A resume
        /// keeps the level it ran at unless this is given.
        #[arg(long, value_name = "LEVEL")]
        effort: Option<String>,
        /// Override the teammate's model for this one spawn (e.g. fable,
        /// claude-fable-5-2). The operator's choice: it may name a reserved
        /// tier, the orchestrator passes it only when the operator asks, and
        /// no fallback replaces it. A resume keeps it.
        #[arg(long, value_name = "MODEL", conflicts_with = "resume")]
        model: Option<String>,
        /// Override the auto role name (<teammate>-<n>).
        #[arg(long, value_name = "NAME")]
        role: Option<String>,
        /// Pane to split. Defaults to the calling pane.
        #[arg(long, value_name = "PANE")]
        from_pane: Option<String>,
        /// Which way to split.
        #[arg(long, default_value = "right")]
        direction: Direction,
        /// Leave the grid alone after spawning. Same as HORCH_TILE=0.
        #[arg(long = "no-tile")]
        untiled: bool,
        /// Never run a fallback teammate when this one's usage pool is short.
        #[arg(long)]
        exact: bool,
        /// Spawn even when every usage pool that could serve it is exhausted.
        #[arg(long)]
        force: bool,
        /// The dead worker (task ledger id) this one replaces: its claim
        /// takes that worker's task and gets its transcript and worktree.
        #[arg(long, value_name = "WORKER")]
        replaces: Option<String>,
        /// The task-ledger run (slug or id) this worker joins. Without it,
        /// the worker joins the active run of this workspace, if any.
        #[arg(long = "run", value_name = "RUN")]
        run: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum WorktreeSubcommand {
    /// Create and claim a worker worktree.
    New { name: String },
    /// Rebase, check, and land one owned worktree.
    Land {
        name: Option<String>,
        #[arg(long, value_name = "CMD")]
        check: Option<String>,
    },
    /// Show registered claims and changed unregistered worktrees.
    List,
    /// List every parked worktree with the facts for a decision, then a
    /// reply table. `triage apply <file|->` runs the decisions of a filled
    /// table (#308).
    Triage {
        /// Print the rows as JSON.
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        action: Option<TriageAction>,
    },
    /// Recreate an archived or trashed worktree folder from its ref.
    Restore { name: String },
}

#[derive(Subcommand)]
pub(crate) enum TriageAction {
    /// Parse a filled reply table and run each decision. `-` reads stdin.
    Apply {
        file: String,
        /// The persona of the tasks that FINISH queues.
        #[arg(long, default_value = "opus")]
        primary: String,
    },
}

impl ProjectCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            ProjectCommand::Worktree { command } => done(worktree_command(ctx, command)),
            ProjectCommand::Sessions {
                json,
                all,
                all_workspaces,
                live,
                role,
            } => done(cmd::sessionscmd::sessions_filtered(
                ctx,
                json,
                all,
                all_workspaces,
                live,
                role.as_deref(),
            )),
            ProjectCommand::Teammates {
                command: Some(command),
                ..
            } => done(cmd::teammatescmd::run(ctx, command)),
            ProjectCommand::Teammates {
                command: None,
                json,
                check,
                matrix,
                new,
                dir,
            } => teammates_command(ctx, json, check, matrix, new.as_deref(), dir.as_deref()),
            ProjectCommand::Cost {
                json: _,
                text,
                dir,
                reprice,
                pricing,
                since,
                records,
                sessions,
            } => done(cmd::cost::cost(
                ctx,
                cmd::cost::CostArgs {
                    text,
                    dir,
                    reprice,
                    pricing,
                    since,
                    records,
                    sessions,
                },
            )),
            ProjectCommand::Spawn {
                args,
                resume,
                phase,
                effort,
                model,
                role,
                from_pane,
                direction,
                untiled,
                exact,
                force,
                replaces,
                run,
            } => done(spawn_command(
                ctx,
                &args,
                cmd::spawn::SpawnArgs {
                    teammate: None,
                    task: String::new(),
                    resume,
                    phase,
                    effort,
                    model,
                    role,
                    from_pane,
                    direction,
                    tiling: TilingMode::from_no_tile(untiled),
                    exact,
                    force,
                    replaces,
                    run,
                },
            )),
        }
    }
}

fn worktree_command(ctx: &mut Ctx, command: WorktreeSubcommand) -> Result<()> {
    match command {
        WorktreeSubcommand::New { name } => cmd::worktree::new(ctx, &name),
        WorktreeSubcommand::Land { name, check } => {
            cmd::worktree::land(ctx, name.as_deref(), check.as_deref())
        }
        WorktreeSubcommand::List => cmd::worktree::list(ctx),
        WorktreeSubcommand::Triage { json, action: None } => cmd::worktree::triage(ctx, json),
        WorktreeSubcommand::Triage {
            action: Some(TriageAction::Apply { file, primary }),
            ..
        } => cmd::worktree::triage_apply(ctx, &file, &primary),
        WorktreeSubcommand::Restore { name } => cmd::worktree::restore(ctx, &name),
    }
}

fn spawn_command(
    ctx: &mut Ctx,
    positionals: &[String],
    mut args: cmd::spawn::SpawnArgs,
) -> Result<()> {
    (args.teammate, args.task) =
        cmd::spawn::split_positionals(positionals, args.resume.as_deref())?;
    output::println(&cmd::spawn::spawn(ctx, args)?);
    Ok(())
}

fn teammates_command(
    ctx: &mut Ctx,
    json: bool,
    check: bool,
    matrix: bool,
    new: Option<&str>,
    dir: Option<&str>,
) -> Result<ExitCode> {
    if let Some(name) = new {
        done(cmd::teammatescmd::new(ctx, name, dir))
    } else if matrix {
        done(cmd::teammatescmd::matrix(ctx, json))
    } else if check {
        cmd::teammatescmd::check(ctx)
    } else {
        done(cmd::teammatescmd::list(ctx, json))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Command};
    use clap::{CommandFactory, Parser};

    #[test]
    fn spawn_accepts_phase_for_fresh_and_resumed_workers() {
        for argv in [
            vec!["horch", "spawn", "codex-sol", "--phase", "research"],
            vec!["horch", "spawn", "--resume", "r1", "--phase", "research"],
        ] {
            match Cli::try_parse_from(argv).unwrap().command {
                Command::Project(ProjectCommand::Spawn { phase, .. }) => {
                    assert_eq!(phase, Some(horch_core::roster::Phase::Research))
                }
                _ => panic!("wrong command"),
            }
        }
        assert!(Cli::try_parse_from(["horch", "spawn", "opus", "--phase", "invalid"]).is_err());
    }

    fn parse_spawn(argv: &[&str]) -> (Result<Option<String>>, Option<String>, Direction) {
        let cli = Cli::try_parse_from(argv).expect("should parse");
        match cli.command {
            Command::Project(ProjectCommand::Spawn {
                args,
                resume,
                direction,
                ..
            }) => (
                cmd::spawn::resolve_positionals(&args, resume.as_deref()),
                resume,
                direction,
            ),
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn spawn_parses_a_teammate() {
        let (teammate, resume, direction) = parse_spawn(&["horch", "spawn", "codex-sol"]);
        assert_eq!(teammate.unwrap().as_deref(), Some("codex-sol"));
        assert!(resume.is_none());
        assert_eq!(direction, Direction::Right, "right is the default");
    }

    #[test]
    fn spawn_parses_a_resume_key_without_a_teammate() {
        let (teammate, resume, _) = parse_spawn(&["horch", "spawn", "--resume", "s-1"]);
        assert_eq!(teammate.unwrap(), None);
        assert_eq!(resume.as_deref(), Some("s-1"));
    }

    #[test]
    fn trf_43_assign_is_gone_and_task_text_spawns_refuse() {
        assert!(Cli::try_parse_from(["horch", "assign", "opus-1", "do it"]).is_err());
        assert!(!Cli::command()
            .get_subcommands()
            .any(|c| c.get_name() == "assign"));
        let (teammate, _, _) = parse_spawn(&["horch", "spawn", "opus", "do it"]);
        let err = format!("{:#}", teammate.unwrap_err());
        assert!(
            err.contains("horch ledger task 'do it' --persona opus"),
            "{err}"
        );
        let (teammate, _, _) = parse_spawn(&["horch", "spawn", "--resume", "s-1", "go on"]);
        let err = format!("{:#}", teammate.unwrap_err());
        assert!(err.contains("horch ledger task 'go on'"), "{err}");
    }

    #[test]
    fn spawn_rejects_an_unknown_teammate_against_the_roster() {
        let cli = Cli::try_parse_from(["horch", "spawn", "haiku"]).unwrap();
        match cli.command {
            Command::Project(ProjectCommand::Spawn { args, resume, .. }) => {
                let name = cmd::spawn::resolve_positionals(&args, resume.as_deref()).unwrap();
                let roster = horch_core::roster::Roster::builtin().unwrap();
                let err = roster
                    .require(name.as_deref().unwrap())
                    .unwrap_err()
                    .to_string();
                assert!(err.contains("unknown teammate 'haiku'"), "{err}");
                assert!(
                    err.contains("sonnet"),
                    "error should list what is available: {err}"
                );
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn spawn_takes_the_gate_flags() {
        match Cli::try_parse_from(["horch", "spawn", "opus", "--exact", "--force"])
            .unwrap()
            .command
        {
            Command::Project(ProjectCommand::Spawn { exact, force, .. }) => assert!(exact && force),
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn spawn_rejects_an_unknown_direction() {
        assert!(Cli::try_parse_from(["horch", "spawn", "sonnet", "--direction", "left"]).is_err());
    }
}
