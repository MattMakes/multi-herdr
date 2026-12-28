#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Command, Output, Stdio};
#[cfg(unix)]
use std::sync::atomic::Ordering;
#[cfg(unix)]
use std::sync::mpsc::{self, RecvTimeoutError};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use anyhow::Context;
use anyhow::{bail, Result};

#[cfg(unix)]
use super::{horch_command, run_horch_quiet};
use crate::messaging::brief::Brief;
#[cfg(unix)]
use crate::messaging::message;
use crate::messaging::{broker, report};
use crate::roster::{HorchAccess, Teammate};
#[cfg(unix)]
use crate::runtime::process;
use crate::runtime::RuntimeContext;
#[cfg(unix)]
use crate::taskledger::finish::check::MAX_CHECK_TIMEOUT;
#[cfg(unix)]
use crate::taskledger::git::Stop;
#[cfg(unix)]
use crate::vcs::outside_root::PaneRoots;

fn report_target(brief: &Brief) -> Option<String> {
    report::target(brief)
}

fn report_args(request: &report::Request) -> Vec<&str> {
    match request {
        report::Request::Progress { text } => vec!["ledger", "progress", text],
        report::Request::Tell { to, text } => vec!["tell", to, text],
        report::Request::Done { text } => vec!["done", text],
        report::Request::Message { name } => vec!["message", name],
    }
}

#[cfg(unix)]
pub(super) fn start_report_server(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    workspace: &str,
    env: &[(String, String)],
) -> Result<Option<report::Server>> {
    if teammate.horch_access != HorchAccess::Report {
        return Ok(None);
    }
    let path = report::socket_path(&ctx.paths.state_root, &brief.record_id);
    let env = env.to_vec();
    let state_root = ctx.paths.state_root.clone();
    let (workspace, role) = (workspace.to_string(), brief.role.clone());
    let exec: Box<report::Executor> = Box::new(move |request: &report::Request| match request {
        report::Request::Message { name } => {
            message::read_spooled_in(&state_root, &workspace, &role, name).map(Some)
        }
        other => run_horch_quiet(&env, &report_args(other)).map(|()| None),
    });
    report::Server::start(path, report_target(brief), exec).map(Some)
}

#[cfg(not(unix))]
pub(super) fn start_report_server(
    _ctx: &RuntimeContext,
    _brief: &Brief,
    teammate: &Teammate,
    _workspace: &str,
    _env: &[(String, String)],
) -> Result<Option<()>> {
    if teammate.horch_access == HorchAccess::Report {
        bail!("horch_access: report needs a Unix host");
    }
    Ok(None)
}

pub(super) fn broker_socket(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
) -> Option<PathBuf> {
    broker::socket_for(&ctx.paths.state_root, teammate, &brief.record_id)
}

#[cfg(unix)]
pub(super) struct OutsideRoot(PathBuf);

#[cfg(unix)]
impl OutsideRoot {
    fn open(folder: PathBuf) -> Result<Self> {
        broker::open_outside(&folder)?;
        Ok(Self(folder))
    }
}

#[cfg(unix)]
impl Drop for OutsideRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(unix)]
const LEFT_FILES_AGE: Duration = Duration::from_secs(2 * 60 * 60);

#[cfg(unix)]
const COMMAND_LIMIT: Duration = Duration::from_secs(60 * 60);

#[cfg(unix)]
const STOP_WAIT: Duration = Duration::from_secs(30);

#[cfg(unix)]
const POLL: Duration = Duration::from_millis(50);

#[cfg(unix)]
fn limit_of(args: &[String]) -> Duration {
    match args.get(..2) {
        Some([ledger, finish]) if ledger == "ledger" && finish == "finish" => {
            3 * MAX_CHECK_TIMEOUT + COMMAND_LIMIT
        }
        _ => COMMAND_LIMIT,
    }
}

#[cfg(unix)]
fn output_within(
    mut command: Command,
    name: &str,
    limit: Duration,
    stop: &Stop,
    stop_wait: Duration,
) -> Result<Output> {
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let running = || format!("running {}", command.get_program().to_string_lossy());
    let running = running();
    let child = command.spawn().with_context(|| running.clone())?;
    let pid = child.id();
    let (ended, end) = mpsc::channel();
    std::thread::spawn(move || drop(ended.send(child.wait_with_output())));
    let limit_at = Instant::now() + limit;
    let mut leave_at = None;
    loop {
        match end.recv_timeout(POLL) {
            Ok(output) => return output.context(running),
            Err(RecvTimeoutError::Disconnected) => bail!("{running}: its result is lost"),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if stop.load(Ordering::SeqCst) && now >= *leave_at.get_or_insert(now + stop_wait) {
            bail!("the pane ends, and horch {name} (PID {pid}) goes on without its parent");
        }
        if now >= limit_at {
            process::kill_pgid(pid);
            bail!(
                "horch {name} ran past its limit of {} s, and the parent of this pane stopped it \
                 (PID {pid}). Run horch ledger status to see what it did, then run the command \
                 again. If it stops again, tell the orchestrator",
                limit.as_secs()
            );
        }
    }
}

#[cfg(unix)]
fn remove_left_files(folder: &Path) {
    let is_left = |path: &Path| -> std::io::Result<bool> {
        let meta = std::fs::symlink_metadata(path)?;
        let age = meta.modified()?.elapsed().unwrap_or_default();
        let has_parent = || UnixStream::connect(path.with_extension("sock")).is_ok();
        Ok(meta.is_dir() && age > LEFT_FILES_AGE && !has_parent())
    };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "files") && is_left(&path).unwrap_or(false) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

#[cfg(unix)]
fn pane_commands(
    ctx: &RuntimeContext,
    socket: &Path,
    teammate: &Teammate,
    env: &[(String, String)],
) -> broker::Commands {
    let (horch, env) = (ctx.bins.horch_exe.clone(), env.to_vec());
    let parent = socket.to_path_buf();
    let run = move |args: &[String], stop: &Stop| {
        let mut command = horch_command(&horch, &env);
        command.env(broker::PARENT_ENV, &parent).args(args);
        let words: Vec<&str> = args.iter().take(2).map(String::as_str).collect();
        output_within(command, &words.join(" "), limit_of(args), stop, STOP_WAIT)
    };
    broker::Commands {
        files: socket.with_extension("files"),
        may_spawn: !teammate.spawn_only.is_empty(),
        run: Box::new(run),
    }
}

#[cfg(unix)]
pub(super) fn start_broker(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    group: Option<&Path>,
    env: &[(String, String)],
) -> Result<Option<(report::Server, Vec<OutsideRoot>)>> {
    let Some(socket) = broker_socket(ctx, brief, teammate) else {
        return Ok(None);
    };
    if let Some(folder) = socket.parent() {
        remove_left_files(folder);
    }
    let ledger = broker::LedgerExecutor::of_pane(ctx, &socket, group.map(Path::to_path_buf))?;
    let roots = ledger.worktrees.iter().flat_map(PaneRoots::folders);
    let opened = roots.map(OutsideRoot::open).collect::<Result<Vec<_>>>()?;
    let exec = broker::PaneExecutor {
        commands: pane_commands(ctx, &socket, teammate, env),
        ledger,
    };
    let identity = broker::Identity {
        worker_id: brief.worker_id.clone().unwrap_or_default(),
    };
    let server = broker::serve(socket, identity, Box::new(exec))?;
    Ok(Some((server, opened)))
}

#[cfg(not(unix))]
pub(super) fn start_broker(
    _ctx: &RuntimeContext,
    _brief: &Brief,
    _teammate: &Teammate,
    _group: Option<&Path>,
    _env: &[(String, String)],
) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(test)]
mod tests;
