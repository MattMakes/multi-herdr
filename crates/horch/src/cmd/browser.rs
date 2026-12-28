use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use clap::{Subcommand, ValueEnum};
use horch_core::browser::endpoint::{self, BrowserStatus, EndpointOptions, LeftBehind};
use horch_core::browser::exclusive::{self, Turn};
use horch_core::browser::holder;
use horch_core::browser::install;
use horch_core::browser::mcp;
use horch_core::browser::supervisor::{self, Stopped};
use horch_core::browser::{self, OsRuntime};
use horch_core::ids::WorkspaceId;
use horch_core::procid;
use horch_core::runtime::RuntimeContext;

use crate::output;

const COMMAND_LIMIT: Duration = Duration::from_secs(900);

#[derive(Subcommand)]
pub enum BrowserCommand {
    /// Print the WebSocket debugger URL of the shared Chrome. Starts it when
    /// none answers.
    Endpoint {
        #[arg(long)]
        json: bool,
        /// The Chrome binary to start. Overrides `HORCH_BROWSER_CHROME`.
        #[arg(long, value_name = "PATH")]
        chrome: Option<PathBuf>,
        /// Seconds without a client before a Chrome started by this call
        /// stops. Overrides `HORCH_BROWSER_IDLE_TIMEOUT_SECS`.
        #[arg(long, value_name = "SECS")]
        idle_timeout: Option<u64>,
    },

    /// Print the path of the `chrome-headless-shell` binary that the shared
    /// Chrome runs. Installs it with `npx` when it is missing.
    Binary,

    /// The state of the shared Chrome of this fleet. Starts nothing.
    Status {
        #[arg(long)]
        json: bool,
        /// Show the shared Chrome of every fleet on this machine.
        #[arg(long)]
        all: bool,
    },

    /// Stop the shared Chrome of this fleet and its supervisor. Succeeds when
    /// it does not run.
    Stop {
        /// End Chrome with SIGTERM and do not ask it to close first.
        #[arg(long)]
        force: bool,
        /// Stop the shared Chrome of every fleet on this machine.
        #[arg(long)]
        all: bool,
    },

    /// Run a command that starts its own Chrome, 1 such command at a time on
    /// this machine.
    RunExclusive {
        /// Print ACQUIRED when the lock is taken, and keep it until stdin
        /// closes or SIGTERM or SIGINT arrives.
        #[arg(long, conflicts_with = "command")]
        hold: bool,
        /// Seconds that the lock can be held. At the limit, horch ends the
        /// command and its process group, releases the lock and exits 124.
        /// The time in line does not count. A command has a limit of 900 s
        /// by default, and `--hold` has none.
        #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(1..))]
        limit: Option<u64>,
        /// The command and its arguments, after `--`.
        #[arg(last = true, required_unless_present = "hold", value_name = "COMMAND")]
        command: Vec<OsString>,
    },

    /// Run an MCP server on stdio, attached to the shared Chrome.
    Mcp {
        #[arg(value_enum)]
        server: McpServer,
    },

    #[command(hide = true)]
    Supervise {
        #[arg(long, value_name = "SECS")]
        idle_timeout: Option<u64>,
        #[arg(long, value_name = "ID")]
        workspace: Option<WorkspaceId>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum McpServer {
    Playwright,
    ChromeDevtools,
}

impl From<McpServer> for mcp::Server {
    fn from(server: McpServer) -> mcp::Server {
        match server {
            McpServer::Playwright => mcp::Server::Playwright,
            McpServer::ChromeDevtools => mcp::Server::ChromeDevtools,
        }
    }
}

static TERM: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_term(_: libc::c_int) {
    TERM.store(true, Ordering::SeqCst);
}

fn exit_between_polls() {
    #[cfg(unix)]
    // SAFETY: the handler only stores to an atomic, which is
    // async-signal-safe.
    unsafe {
        let handler = on_term as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
    }
}

pub fn run(ctx: &RuntimeContext, command: BrowserCommand) -> Result<ExitCode> {
    match command {
        BrowserCommand::RunExclusive { .. } if ctx.settings.browser.exclusive_held => {
            eprintln!(
                "horch: this call already runs under `horch browser run-exclusive`; remove the inner `run-exclusive` wrapper."
            );
            return Ok(ExitCode::from(2));
        }
        BrowserCommand::RunExclusive {
            hold: is_hold,
            limit,
            command,
        } => {
            let limit = limit.map(Duration::from_secs);
            return match is_hold {
                true => hold(ctx, limit),
                false => run_exclusive(ctx, limit.unwrap_or(COMMAND_LIMIT), &command),
            };
        }
        BrowserCommand::Mcp { server } => {
            let status = mcp::run(ctx, server.into())?;
            return Ok(exit_code(status.code().unwrap_or(1)));
        }
        BrowserCommand::Endpoint {
            json,
            chrome,
            idle_timeout,
        } => {
            let options = EndpointOptions {
                chrome,
                idle_timeout: idle_timeout.map(Duration::from_secs),
            };
            let found = endpoint::ensure(ctx, &OsRuntime, &options)?;
            output::println(&match json {
                true => serde_json::to_string_pretty(&found)?,
                false => found.ws_url,
            });
        }
        BrowserCommand::Binary => {
            output::println(&install::binary(ctx)?.display().to_string());
        }
        BrowserCommand::Status { json, all } => status(ctx, json, all)?,
        BrowserCommand::Stop { force, all } => stop(ctx, force, all)?,
        BrowserCommand::Supervise {
            idle_timeout,
            workspace,
        } => {
            exit_between_polls();
            let ctx = match workspace {
                Some(fleet) => ctx.in_workspace(Some(fleet)),
                None => ctx.clone(),
            };
            let idle_timeout = idle_timeout.map(Duration::from_secs);
            let stop = || TERM.load(Ordering::SeqCst);
            supervisor::supervise(&ctx, &OsRuntime, idle_timeout, &stop)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn fleets(ctx: &RuntimeContext, all: bool) -> Vec<RuntimeContext> {
    match all {
        true => browser::instances(&ctx.paths.state_root)
            .into_iter()
            .map(|fleet| ctx.in_workspace(fleet))
            .collect(),
        false => vec![ctx.clone()],
    }
}

fn status(ctx: &RuntimeContext, json: bool, all: bool) -> Result<()> {
    let found: Vec<BrowserStatus> = fleets(ctx, all)
        .iter()
        .map(|fleet| endpoint::status(fleet, &OsRuntime))
        .collect();
    let text = match (json, all) {
        (true, true) => serde_json::to_string_pretty(&found)?,
        (true, false) => serde_json::to_string_pretty(&found[0])?,
        (false, true) => found
            .iter()
            .map(status_text)
            .collect::<Vec<_>>()
            .join("\n\n"),
        (false, false) => status_text(&found[0]) + &left_behind_text(&found[0].left_behind),
    };
    if !text.is_empty() {
        output::println(&text);
    }
    Ok(())
}

fn stop(ctx: &RuntimeContext, force: bool, all: bool) -> Result<()> {
    let fleets = fleets(ctx, all);
    if fleets.is_empty() {
        output::println("No shared Chrome was running.");
    }
    for fleet in &fleets {
        let said = match supervisor::stop(fleet, &OsRuntime, force)? {
            Stopped::Stopped => "The shared Chrome is stopped.",
            Stopped::WasStopped => "The shared Chrome was not running.",
        };
        output::println(&match all {
            true => format!("{}: {said}", fleet_label(fleet)),
            false => said.to_string(),
        });
    }
    Ok(())
}

fn fleet_label(ctx: &RuntimeContext) -> String {
    match &ctx.herdr.workspace {
        Some(fleet) => format!("fleet {fleet}"),
        None => "local".to_string(),
    }
}

static SIGNALS: AtomicU32 = AtomicU32::new(0);

#[cfg(unix)]
extern "C" fn on_signal(signal: libc::c_int) {
    SIGNALS.fetch_or(1 << signal, Ordering::SeqCst);
}

fn catch_term_and_int() {
    #[cfg(unix)]
    {
        let mut caught = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        // SAFETY: sigemptyset initializes the set that the pointer names.
        unsafe { libc::sigemptyset(caught.as_mut_ptr()) };
        for signal in [libc::SIGTERM, libc::SIGINT] {
            let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            // SAFETY: the handler only updates an atomic, which is async-signal-safe.
            unsafe { libc::signal(signal, handler) };
            // SAFETY: sigemptyset above initialized the set.
            unsafe { libc::sigaddset(caught.as_mut_ptr(), signal) };
        }
        // SAFETY: the set is initialized, and a null old-set pointer is allowed.
        unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, caught.as_ptr(), std::ptr::null_mut()) };
    }
}

fn next_signal() -> Option<i32> {
    let pending = SIGNALS.load(Ordering::SeqCst);
    let signal = i32::try_from(pending.trailing_zeros())
        .ok()
        .filter(|s| *s < 32)?;
    SIGNALS.fetch_and(!(1 << signal), Ordering::SeqCst);
    Some(signal)
}

fn stopped_by_signal() -> Option<i32> {
    next_signal().map(exclusive::exit_code_of_signal)
}

fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn run_exclusive(ctx: &RuntimeContext, limit: Duration, command: &[OsString]) -> Result<ExitCode> {
    catch_term_and_int();
    let work = holder::shown_command(command);
    let lock = match exclusive::acquire(ctx, &work, &|| Ok(stopped_by_signal()))? {
        Turn::Held(lock) => lock,
        Turn::Stopped { code } => return Ok(exit_code(code)),
    };
    let code = exclusive::run(&lock, command, limit, &next_signal)?;
    Ok(exit_code(code))
}

fn hold(ctx: &RuntimeContext, limit: Option<Duration>) -> Result<ExitCode> {
    catch_term_and_int();
    let caller = procid::parent(std::process::id())
        .map_or("an unknown process".to_string(), |pid| format!("pid {pid}"));
    let input = watch_stdin();
    let closed = || match input.try_recv() {
        Err(TryRecvError::Disconnected) => bail!("stdin closed before the lock was free"),
        _ => Ok(stopped_by_signal()),
    };
    let _lock = match exclusive::acquire(ctx, &format!("--hold for {caller}"), &closed)? {
        Turn::Held(lock) => lock,
        Turn::Stopped { code } => return Ok(exit_code(code)),
    };
    let started = Instant::now();
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(b"ACQUIRED\n")?;
    stdout.flush()?;
    while next_signal().is_none()
        && input.recv_timeout(exclusive::POLL) != Err(RecvTimeoutError::Disconnected)
    {
        if let Some(limit) = limit.filter(|limit| started.elapsed() >= *limit) {
            exclusive::say(&format!(
                "releasing the exclusive browser lock, because {caller} held it for its limit of {} s. horch did not end {caller}, and its browser can now run together with another one. Stop that work, or give it a longer limit: horch browser run-exclusive --hold --limit <seconds>",
                limit.as_secs()
            ));
            return Ok(exit_code(exclusive::EXIT_AT_LIMIT));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn watch_stdin() -> Receiver<()> {
    let (open, input) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _open = open;
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    });
    input
}

fn left_behind_text(found: &[LeftBehind]) -> String {
    let line = |old: &LeftBehind| {
        let pid = old.pid.map_or("unknown".to_string(), |pid| pid.to_string());
        let fleet = old
            .fleet
            .as_deref()
            .map_or("local".to_string(), |id| format!("fleet {id}"));
        format!(
            "\nold Chrome:    pid {pid} of {fleet} has no current supervisor. The next start of a shared Chrome gives it one, which stops it when no client uses it."
        )
    };
    found.iter().map(line).collect()
}

fn status_text(status: &BrowserStatus) -> String {
    let running = if status.running { "running" } else { "stopped" };
    let pid = status.pid.map(|pid| match status.pid_alive {
        Some(true) => format!("{pid} (alive)"),
        _ => format!("{pid} (dead)"),
    });
    let count = |n: Option<usize>| n.map(|n| n.to_string());
    let supervisor = status.supervisor.as_ref().map(|s| match s.alive {
        true => format!("{} (alive)", s.pid),
        false => format!("{} (dead)", s.pid),
    });
    let idle = status.idle_secs.map(|s| format!("{s}s"));
    let or_dash = |v: Option<String>| v.unwrap_or_else(|| "-".to_string());
    [
        format!("shared Chrome: {running}"),
        format!(
            "fleet:         {}",
            status.fleet.as_deref().unwrap_or("local")
        ),
        format!("pid:           {}", or_dash(pid)),
        format!("http:          {}", or_dash(status.http_url.clone())),
        format!("websocket:     {}", or_dash(status.ws_url.clone())),
        format!("profile:       {}", status.profile.display()),
        format!("pages:         {}", or_dash(count(status.pages))),
        format!("contexts:      {}", or_dash(count(status.contexts))),
        format!("supervisor:    {}", or_dash(supervisor)),
        format!(
            "idle:          {} of {}s",
            or_dash(idle),
            status.idle_timeout_secs
        ),
        format!(
            "fleet Chromes: {} (limit {})",
            or_dash(count(status.guard.count)),
            status.guard.limit
        ),
    ]
    .join("\n")
}
