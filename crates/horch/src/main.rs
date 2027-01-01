mod cli;
mod cmd;
#[cfg(all(test, unix))]
mod test_support;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};
use horch::{bootstrap, exit, output};
use horch_core::execution::service::SpawnError;
use horch_core::runtime::{EnvSource, ProcessEnv};
use horch_core::workspace::HerdrFailed;

use cli::grid::GridCommand;
use cli::launch::LaunchCommand;
use cli::measure::MeasureCommand;
use cli::messaging::MessagingCommand;
use cli::project::{ProjectCommand, WorktreeSubcommand};
use cli::session::SessionCommand;
use cli::tool::ToolCommand;
use cli::{done, joined, Ctx};

#[derive(Parser)]
#[command(
    name = "horch",
    version,
    about = "Multi-agent orchestration layouts for herdr",
    long_about = "Multi-agent orchestration layouts for herdr (https://herdr.dev).\n\n\
                  Every recipe needs a running herdr server (launch the herdr app, or\n\
                  `herdr server` headless) and works from any terminal.",
    subcommand_required = true,
    arg_required_else_help = true
)]
struct Cli {
    /// Pane host backend (`herdr` or `hc`). Overrides `HORCH_BACKEND` and pane detection.
    #[arg(long, global = true, value_name = "BACKEND")]
    backend: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Launch(LaunchCommand),

    #[command(flatten)]
    Messaging(MessagingCommand),

    #[command(flatten)]
    Session(SessionCommand),

    #[command(flatten)]
    Project(ProjectCommand),

    #[command(flatten)]
    Measure(MeasureCommand),

    #[command(flatten)]
    Grid(GridCommand),

    #[command(flatten)]
    Tool(ToolCommand),
}

fn main() -> std::process::ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    if let [_, hook, record, rest @ ..] = argv.as_slice() {
        if hook == "hook" && record == "record" {
            return cmd::hook::main(rest);
        }
    }
    match run() {
        Ok(code) => code,
        Err(_) if starts_session_start_hook(&argv) => std::process::ExitCode::SUCCESS,
        Err(e) if starts_a_hook_run(&argv) => {
            report_failed_hook_run(&argv, &e);
            std::process::ExitCode::SUCCESS
        }
        Err(e)
            if matches!(
                e.downcast_ref::<SpawnError>(),
                Some(SpawnError::Refused { .. })
            ) =>
        {
            eprintln!("horch: {e}");
            std::process::ExitCode::from(exit::REFUSED)
        }
        Err(e) => {
            eprintln!("horch: {e:#}");
            let argv: Vec<String> = std::env::args().collect();
            let sandbox = ProcessEnv.var("CODEX_SANDBOX");
            let command = plain_command(&argv);
            let hint = codex_sandbox_hint(&e, sandbox.as_deref(), &command)
                .or_else(|| closed_ledger_hint(&e, &command))
                .or_else(|| refused_write_hint(&e, sandbox.as_deref(), &command));
            if let Some(hint) = hint {
                eprintln!("horch: {hint}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn starts_session_start_hook(argv: &[OsString]) -> bool {
    matches!(argv, [_, hook, start, ..] if hook == "hook" && start == "session-start")
}

fn starts_a_hook_run(argv: &[OsString]) -> bool {
    matches!(argv, [_, hook, run, ..] if hook == "hook" && run == "run")
}

fn report_failed_hook_run(argv: &[OsString], e: &anyhow::Error) {
    eprintln!("horch: no hook ran: {e:#}");
    if let Some(spec) = spec_argument(argv) {
        if let Err(e) = horch_core::hooks::spec::mark_runner_failure(&spec) {
            eprintln!("horch: the failure was not recorded: {e:#}");
        }
    }
}

fn spec_argument(argv: &[OsString]) -> Option<PathBuf> {
    let at = argv
        .iter()
        .position(|word| word == "--spec" || word.to_string_lossy().starts_with("--spec="))?;
    match argv[at].to_str()?.strip_prefix("--spec=") {
        Some(path) => Some(path.into()),
        None => argv.get(at + 1).map(PathBuf::from),
    }
}

fn codex_sandbox_hint(
    e: &anyhow::Error,
    codex_sandbox: Option<&str>,
    command: &str,
) -> Option<String> {
    fn herdr_failed(e: &anyhow::Error) -> bool {
        e.chain()
            .any(|c| c.is::<HerdrFailed>() || c.is::<horch_core::workspace::HcFailed>())
    }
    (codex_sandbox.is_some() && herdr_failed(e)).then(|| {
        format!(
            "this ran inside the Codex sandbox, which blocks herdr's socket and the \
             channel relay. It is not a fleet failure. {}",
            run_alone(command)
        )
    })
}

fn refused_write_hint(
    e: &anyhow::Error,
    codex_sandbox: Option<&str>,
    command: &str,
) -> Option<String> {
    use std::io::ErrorKind::{PermissionDenied, ReadOnlyFilesystem};
    let refused = e
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|e| matches!(e.kind(), PermissionDenied | ReadOnlyFilesystem));
    (codex_sandbox.is_some() && refused).then(|| {
        format!(
            "this ran inside the Codex sandbox, which refused a write. It closes the \
             mail and the telemetry of horch, also for a script. {}",
            run_alone(command)
        )
    })
}

fn closed_ledger_hint(e: &anyhow::Error, command: &str) -> Option<String> {
    horch_core::taskledger::store::refused_write(e).then(|| {
        format!(
            "this process cannot write the task ledger. The sandbox of a Codex pane \
             closes it, also for a script. {}",
            run_alone(command)
        )
    })
}

fn run_alone(command: &str) -> String {
    format!(
        "Write any file in a separate command first. Then run exactly this, as the \
         whole command, with no variable prefix, `env`, `export`, `cd`, `;`, `&&`, \
         `|`, redirect, heredoc or script:\n  {command}"
    )
}

fn plain_command(argv: &[String]) -> String {
    let words = argv.iter().skip(1).map(|word| {
        let plain = !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@%+,".contains(&b));
        if plain {
            word.clone()
        } else {
            format!("'{}'", word.replace('\'', r"'\''"))
        }
    });
    std::iter::once("horch".to_string())
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}

fn run() -> Result<std::process::ExitCode> {
    let cli = parsed_command()?;
    let mut ctx = bootstrap::context_with_backend(cli.backend.as_deref())?;
    let report_socket = ctx.report_socket.clone();
    if let Some(socket) = report_socket.filter(|_| !cli.command.runs_hooks()) {
        return done(cmd::messaging::report_mode(
            &socket,
            cli.command.report_request(),
        ));
    }
    if let Some(socket) = &ctx.broker_socket {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if horch_core::messaging::broker::runs_in_the_parent(&args) {
            let command = cli.command.ledger_command();
            let ran = cmd::taskledger_broker::run_in_the_parent(socket, args, command)?;
            if let Some(code) = ran {
                return Ok(code);
            }
        }
    }
    cli.command.warn_stale(&ctx);
    if cli.command.adopts_identity() {
        cmd::restore::adopt_restored_identity(&mut ctx);
    }
    let remind = cli.command.reminds();
    let starts_a_quiet_watchdog = cli.command.starts_a_quiet_watchdog();
    let result = cli.command.dispatch(&mut ctx);
    if remind {
        cmd::messaging::remind_pending(&ctx);
    }
    if starts_a_quiet_watchdog {
        cmd::taskledger_watch::ensure(&ctx);
    }
    result
}

fn parsed_command() -> Result<Cli> {
    let argv: Vec<OsString> = std::env::args_os().collect();
    match Cli::try_parse_from(&argv) {
        Ok(cli) => Ok(cli),
        Err(e)
            if e.use_stderr() && (starts_a_hook_run(&argv) || starts_session_start_hook(&argv)) =>
        {
            Err(e.into())
        }
        Err(e) => e.exit(),
    }
}

impl Command {
    fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            Command::Launch(c) => c.dispatch(ctx),
            Command::Messaging(c) => c.dispatch(ctx),
            Command::Session(c) => c.dispatch(ctx),
            Command::Project(c) => c.dispatch(ctx),
            Command::Measure(c) => c.dispatch(ctx),
            Command::Grid(c) => c.dispatch(ctx),
            Command::Tool(c) => c.dispatch(ctx),
        }
    }

    fn report_request(self) -> Option<horch_core::messaging::report::Request> {
        use horch_core::messaging::report::Request;
        match self {
            Command::Messaging(MessagingCommand::Tell {
                role,
                message,
                answers: None,
            }) => Some(Request::Tell {
                to: role,
                text: joined(&message),
            }),
            Command::Messaging(MessagingCommand::Message { file }) => Some(Request::Message {
                name: file.file_name()?.to_str()?.to_string(),
            }),
            Command::Session(SessionCommand::Done {
                unlanded: None,
                summary,
            }) => Some(Request::Done {
                text: joined(&summary),
            }),
            Command::Grid(GridCommand::Ledger { command }) => {
                cmd::taskledger::report_request(&command)
            }
            _ => None,
        }
    }

    fn ledger_command(&self) -> Option<&cmd::taskledger::LedgerCommand> {
        match self {
            Command::Grid(GridCommand::Ledger { command }) => Some(command),
            _ => None,
        }
    }

    fn runs_hooks(&self) -> bool {
        matches!(
            self,
            Command::Tool(ToolCommand::Hook {
                command: cmd::hookcmd::HookCommand::Run { .. }
                    | cmd::hookcmd::HookCommand::SessionStart { .. }
            })
        )
    }

    fn warn_stale(&self, ctx: &Ctx) {
        match self {
            Command::Tool(ToolCommand::Doctor { .. }) => cmd::selfupdate::doctor_warning(ctx),
            Command::Project(ProjectCommand::Spawn { .. })
            | Command::Messaging(MessagingCommand::Inbox { .. }) => {
                cmd::selfupdate::stale_warning(ctx)
            }
            _ => {}
        }
    }

    fn adopts_identity(&self) -> bool {
        matches!(
            self,
            Command::Messaging(
                MessagingCommand::Tell { .. }
                    | MessagingCommand::Inbox { .. }
                    | MessagingCommand::Note { .. }
            ) | Command::Session(SessionCommand::Done { .. })
                | Command::Grid(GridCommand::Ledger { .. })
        )
    }

    fn reminds(&self) -> bool {
        if self.runs_hooks() {
            return false;
        }
        !matches!(
            self,
            Command::Launch(LaunchCommand::Channel { .. } | LaunchCommand::Mail { .. })
                | Command::Tool(
                    ToolCommand::Worker { .. }
                        | ToolCommand::Browser {
                            command: cmd::browser::BrowserCommand::Supervise { .. }
                                | cmd::browser::BrowserCommand::RunExclusive { .. }
                                | cmd::browser::BrowserCommand::Mcp { .. }
                        }
                )
                | Command::Grid(GridCommand::Tile { .. } | GridCommand::Balance { .. })
                | Command::Messaging(MessagingCommand::Inbox { roles: false, .. })
        )
    }

    fn starts_a_quiet_watchdog(&self) -> bool {
        match self {
            Command::Grid(GridCommand::Ledger { command }) => command.starts_a_quiet_watchdog(),
            Command::Tool(ToolCommand::Review(args)) => !args.only_checks(),
            _ => matches!(
                self,
                Command::Launch(
                    LaunchCommand::Mail { .. }
                        | LaunchCommand::Fleet { .. }
                        | LaunchCommand::Orchestration { .. }
                ) | Command::Messaging(
                    MessagingCommand::Tell { .. }
                        | MessagingCommand::Note { .. }
                        | MessagingCommand::Inbox {
                            roles: false,
                            peek: false
                        }
                ) | Command::Session(
                    SessionCommand::Compact { .. }
                        | SessionCommand::Mode { .. }
                        | SessionCommand::Done { .. }
                ) | Command::Project(
                    ProjectCommand::Spawn { .. }
                        | ProjectCommand::Worktree {
                            command: WorktreeSubcommand::New { .. }
                                | WorktreeSubcommand::Land { .. }
                                | WorktreeSubcommand::Restore { .. }
                                | WorktreeSubcommand::Triage {
                                    action: Some(_),
                                    ..
                                }
                        }
                ) | Command::Tool(ToolCommand::PaneLaunch { .. } | ToolCommand::Register { .. })
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[cfg(unix)]
    #[test]
    fn report_mode_sends_3_commands_and_refuses_the_rest() {
        use horch_core::messaging::report::{self, Request};
        use std::sync::{Arc, Mutex};
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let path = report::socket_path(tmp.path(), "r1");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let exec: Box<report::Executor> = Box::new(move |r: &Request| {
            log.lock().unwrap().push(r.clone());
            Ok(None)
        });
        let _server =
            report::Server::start(path.clone(), Some("orchestrator".into()), exec).unwrap();
        let run = |argv: &[&str]| {
            let cli = Cli::try_parse_from(argv).unwrap();
            cmd::messaging::report_mode(&path, cli.command.report_request())
        };
        run(&["horch", "ledger", "progress", "step 1"]).unwrap();
        run(&["horch", "tell", "orchestrator", "[r] NOTE:", "hi"]).unwrap();
        run(&["horch", "done", "all", "done"]).unwrap();
        let err = run(&["horch", "tell", "sonnet-1", "x"]).unwrap_err();
        assert!(err.to_string().contains("only to orchestrator"), "{err}");
        for argv in [
            &["horch", "spawn", "opus"][..],
            &["horch", "note", "x"],
            &["horch", "inbox"],
            &["horch", "ledger", "status"],
            &["horch", "ledger", "note", "x"],
            &["horch", "done", "--unlanded", "why", "x"],
        ] {
            let err = run(argv).unwrap_err();
            assert!(
                err.to_string().contains("horch_access: report"),
                "{argv:?}: {err}"
            );
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                Request::Progress {
                    text: "step 1".into()
                },
                Request::Tell {
                    to: "orchestrator".into(),
                    text: "[r] NOTE: hi".into()
                },
                Request::Done {
                    text: "all done".into()
                },
            ]
        );
    }

    #[test]
    fn a_command_with_a_file_sends_its_words_without_the_path() {
        let split = |argv: &[&str]| {
            let cli = Cli::try_parse_from(argv).unwrap();
            let command = cli.command.ledger_command().unwrap();
            cmd::taskledger::words_and_files(command)
        };
        let expected = |words: &[&str], files: &[&str]| {
            let words = words.iter().map(|w| w.to_string()).collect();
            Some((words, files.iter().map(PathBuf::from).collect()))
        };
        let debug = [
            "horch",
            "ledger",
            "debug",
            "a title",
            "--evidence",
            "e.log",
            "--own",
            "a.rs",
            "--blocks-me",
        ];
        let words = [
            "ledger",
            "debug",
            "--own=a.rs",
            "--blocks-me",
            "--",
            "a title",
        ];
        assert_eq!(split(&debug), expected(&words, &["e.log"]));
        let done = [
            "horch",
            "ledger",
            "done",
            "all",
            "done",
            "--output",
            "a.md",
            "--output=b.md",
            "--unlanded",
            "why",
        ];
        let words = ["ledger", "done", "--unlanded=why", "--", "all", "done"];
        assert_eq!(split(&done), expected(&words, &["a.md", "b.md"]));
        let handoff = ["horch", "ledger", "handoff", "/h/next.md"];
        assert_eq!(
            split(&handoff),
            expected(&["ledger", "handoff"], &["/h/next.md"])
        );
        let note = ["horch", "ledger", "pr-note", "n.md"];
        assert_eq!(split(&note), expected(&["ledger", "pr-note"], &["n.md"]));
        let none = ["horch", "ledger", "pr-note", "--no-section", "a repair"];
        let words = ["ledger", "pr-note", "--no-section=a repair"];
        assert_eq!(split(&none), expected(&words, &[]));
        assert_eq!(split(&["horch", "ledger", "claim"]), None);
    }

    #[test]
    fn report_mode_sends_only_the_file_name_of_a_message() {
        use horch_core::messaging::report::Request;
        for given in ["m-1.md", "/state/messages/w1/m-1.md", "../../m-1.md"] {
            let cli = Cli::try_parse_from(["horch", "message", given]).unwrap();
            assert_eq!(
                cli.command.report_request(),
                Some(Request::Message {
                    name: "m-1.md".into()
                }),
                "{given}"
            );
        }
        let cli = Cli::try_parse_from(["horch", "message", "/"]).unwrap();
        assert_eq!(cli.command.report_request(), None);
    }

    #[cfg(unix)]
    fn herdr_denied() -> anyhow::Error {
        use std::os::unix::process::ExitStatusExt;
        HerdrFailed {
            command: "pane get wT:p1".into(),
            status: std::process::ExitStatus::from_raw(256),
            stderr: r#"Error: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }"#
                .into(),
        }
        .into()
    }

    #[cfg(unix)]
    #[test]
    fn a_herdr_failure_in_the_codex_sandbox_says_to_run_horch_alone() {
        let spawn: anyhow::Error = SpawnError::LaunchFailed {
            id: horch_core::ids::ExecutionId::new("1a00fce6-6ca6-42ab-9d41-9cff5404221b").unwrap(),
            stage: horch_core::execution::LaunchStage::Split,
            source: herdr_denied(),
        }
        .into();
        for e in [herdr_denied(), herdr_denied().context("horch tell"), spawn] {
            let hint = codex_sandbox_hint(&e, Some("seatbelt"), "horch spawn x").unwrap();
            assert!(hint.contains("as the whole command"), "{hint}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn w2_the_sandbox_hint_names_the_exact_command() {
        let argv = ["horch", "done", "It's finished; tests pass"].map(String::from);
        let command = plain_command(&argv);
        assert_eq!(command, r#"horch done 'It'\''s finished; tests pass'"#);
        let done = herdr_denied().context("horch done: the report did not reach the orchestrator");
        let hint = codex_sandbox_hint(&done, Some("seatbelt"), &command).unwrap();
        assert!(hint.ends_with(&format!("\n  {command}")), "{hint}");
        assert!(hint.contains("variable prefix"), "{hint}");
        assert_eq!(
            plain_command(&["horch", "note", "x"].map(String::from)),
            "horch note x"
        );
    }

    #[test]
    fn a_command_that_cannot_write_the_ledger_names_the_plain_command() {
        use horch_core::taskledger::Store;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        let refused = Store::open_read_only(&path)
            .unwrap()
            .immediate(|tx| Ok(tx.execute("DELETE FROM projects", [])?))
            .unwrap_err();
        let command = plain_command(&["horch", "note", "it is red"].map(String::from));
        let hint = closed_ledger_hint(&refused.context("horch note"), &command).unwrap();
        assert!(hint.ends_with("\n  horch note 'it is red'"), "{hint}");
        assert!(hint.contains("also for a script"), "{hint}");
        let other = anyhow::anyhow!("roster: no teammate named 'x'");
        assert_eq!(closed_ledger_hint(&other, &command), None);
    }

    #[test]
    fn a_write_that_the_codex_sandbox_refuses_names_the_plain_command() {
        use std::io::ErrorKind::{NotFound, PermissionDenied, ReadOnlyFilesystem};
        let failed = |kind| anyhow::Error::from(std::io::Error::from(kind)).context("horch tell");
        let command =
            plain_command(&["horch", "tell", "orchestrator", "it is red"].map(String::from));
        for kind in [PermissionDenied, ReadOnlyFilesystem] {
            let hint = refused_write_hint(&failed(kind), Some("seatbelt"), &command).unwrap();
            assert!(
                hint.ends_with("\n  horch tell orchestrator 'it is red'"),
                "{hint}"
            );
            assert!(hint.contains("also for a script"), "{hint}");
            assert_eq!(refused_write_hint(&failed(kind), None, &command), None);
        }
        assert_eq!(
            refused_write_hint(&failed(NotFound), Some("seatbelt"), &command),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn no_sandbox_hint_outside_the_sandbox_or_for_another_failure() {
        assert_eq!(codex_sandbox_hint(&herdr_denied(), None, "horch x"), None);
        let other = anyhow::anyhow!("roster: no teammate named 'x'");
        assert_eq!(
            codex_sandbox_hint(&other, Some("seatbelt"), "horch x"),
            None
        );
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    fn group_of(command: &Command) -> &'static str {
        match command {
            Command::Launch(_) => "launch",
            Command::Messaging(_) => "messaging",
            Command::Session(_) => "session",
            Command::Project(_) => "project",
            Command::Measure(_) => "measure",
            Command::Grid(_) => "grid",
            Command::Tool(_) => "tool",
        }
    }

    #[test]
    fn the_telemetry_and_fleet_commands_parse_into_their_groups() {
        for (argv, group) in [
            (vec!["horch", "telemetry"], "measure"),
            (vec!["horch", "telemetry", "ensure"], "measure"),
            (vec!["horch", "telemetry", "collect", "--once"], "measure"),
            (
                vec![
                    "horch", "usage", "--json", "--by", "plan", "--window", "today",
                ],
                "measure",
            ),
            (vec!["horch", "quota", "--refresh", "--json"], "measure"),
            (vec!["horch", "route", "researcher", "--json"], "measure"),
            (vec!["horch", "fleet", "auto"], "launch"),
            (
                vec![
                    "horch",
                    "fleet",
                    "--resume",
                    "0b6f8c1e-6c0e-4a43-9d7e-3f2a1b4c5d6e",
                ],
                "launch",
            ),
            (
                vec!["horch", "fleet", "sol", "--resume", "thread-1"],
                "launch",
            ),
        ] {
            let cli = Cli::try_parse_from(argv.clone()).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
            assert_eq!(group_of(&cli.command), group, "{argv:?}");
        }
    }

    #[test]
    fn help_lists_the_same_commands_in_the_same_order() {
        let cmd = Cli::command();
        let listed: Vec<(&str, bool)> = cmd
            .get_subcommands()
            .map(|c| (c.get_name(), c.is_hide_set()))
            .collect();
        let expected = [
            ("channel", true),
            ("mail", true),
            ("fleet", false),
            ("orchestration", false),
            ("update", false),
            ("tell", false),
            ("inbox", false),
            ("message", false),
            ("peek", false),
            ("note", false),
            ("context", false),
            ("compact", false),
            ("mode", false),
            ("done", false),
            ("worktree", false),
            ("sessions", false),
            ("teammates", false),
            ("cost", false),
            ("spawn", false),
            ("usage", false),
            ("journal", false),
            ("agent-list", false),
            ("quota", false),
            ("route", false),
            ("telemetry", false),
            ("layout", false),
            ("tile", false),
            ("balance", false),
            ("ledger", false),
            ("skills", false),
            ("rules", false),
            ("marketplace", false),
            ("doctor", false),
            ("install", false),
            ("self-update", false),
            ("review", false),
            ("browser", false),
            ("workflow", false),
            ("hook", false),
            ("hooks", false),
            ("smoke", false),
            ("worker", true),
            ("pane-launch", true),
            ("register", true),
            ("close-pane", true),
        ];
        assert_eq!(listed, expected);
    }

    #[test]
    fn command_policies_follow_the_command() {
        let parse = |argv: &[&str]| Cli::try_parse_from(argv).unwrap().command;
        let inbox_roles = parse(&["horch", "inbox", "--roles"]);
        let inbox_mail = parse(&["horch", "inbox"]);
        assert!(inbox_roles.reminds() && !inbox_mail.reminds());
        assert!(!parse(&["horch", "tile"]).reminds());
        let supervise = parse(&["horch", "browser", "supervise"]);
        assert!(!supervise.reminds());
        let exclusive = parse(&["horch", "browser", "run-exclusive", "--hold"]);
        assert!(!exclusive.reminds());
        let mcp = parse(&["horch", "browser", "mcp", "playwright"]);
        assert!(!mcp.reminds());
        let hook = "horch hook run --spec s --event turn_end";
        let hook = parse(&hook.split(' ').collect::<Vec<_>>());
        assert!(!hook.reminds() && hook.runs_hooks());
        let hook_off = parse(&["horch", "hook", "off", "all"]);
        assert!(hook_off.reminds() && !hook_off.runs_hooks());
        assert!(parse(&["horch", "done", "x"]).adopts_identity());
        assert!(parse(&["horch", "ledger", "path"]).adopts_identity());
        assert!(!parse(&["horch", "peek", "r"]).adopts_identity());
    }

    const STARTS_A_WATCHDOG: [&str; 23] = [
        "mail courier --workspace w1",
        "fleet",
        "fleet stop",
        "orchestration",
        "tell r hello",
        "inbox",
        "note text",
        "compact r",
        "mode r plan",
        "done text",
        "worktree new n",
        "worktree land",
        "worktree restore n",
        "worktree triage apply f",
        "spawn opus",
        "ledger claim",
        "ledger add --file f --primary opus",
        "ledger finish",
        "review f",
        "review answer q1 text --slug s",
        "pane-launch --role r --kind fleet-orchestrator",
        "register r",
        "ledger auto-spawn resume",
    ];

    const STARTS_NO_WATCHDOG: [&str; 51] = [
        "channel serve --agent claude",
        "update",
        "inbox --roles",
        "inbox --peek",
        "message f",
        "peek r",
        "context",
        "worktree list",
        "worktree triage",
        "sessions",
        "teammates",
        "cost",
        "usage",
        "journal",
        "hooks status",
        "agent-list",
        "quota",
        "route opus",
        "telemetry",
        "telemetry ensure",
        "telemetry url",
        "telemetry open",
        "telemetry collect --once",
        "layout",
        "tile",
        "balance",
        "ledger watch",
        "ledger status",
        "ledger facts",
        "ledger path",
        "skills",
        "skills read tdd",
        "skills search text",
        "rules list",
        "rules evaluate --run s",
        "marketplace list",
        "doctor",
        "install",
        "self-update",
        "review check f",
        "browser supervise",
        "browser run-exclusive --hold",
        "browser mcp playwright",
        "browser status",
        "workflow list",
        "hook run --spec s --event turn_end",
        "hook list",
        "hook off all",
        "smoke fleet",
        "worker r",
        "close-pane p1",
    ];

    #[test]
    fn only_a_command_that_changes_the_work_of_a_run_starts_a_quiet_watchdog() {
        let starts = |line: &str| {
            let argv = std::iter::once("horch").chain(line.split(' '));
            let cli = Cli::try_parse_from(argv).unwrap_or_else(|e| panic!("{line}: {e}"));
            cli.command.starts_a_quiet_watchdog()
        };
        for line in STARTS_A_WATCHDOG {
            assert!(starts(line), "{line}");
        }
        for line in STARTS_NO_WATCHDOG {
            assert!(!starts(line), "{line}");
        }
        let judged = [&STARTS_A_WATCHDOG[..], &STARTS_NO_WATCHDOG[..]].concat();
        for command in Cli::command().get_subcommands() {
            let name = command.get_name();
            let is_judged = judged
                .iter()
                .any(|line| line.split(' ').next() == Some(name));
            assert!(is_judged, "{name} is in neither list");
        }
    }

    #[test]
    fn bare_horch_shows_help_rather_than_doing_something() {
        let err = Cli::try_parse_from(["horch"])
            .err()
            .expect("bare `horch` must not resolve to a command");
        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }
}
