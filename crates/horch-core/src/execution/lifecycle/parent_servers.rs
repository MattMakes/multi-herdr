use std::path::{Path, PathBuf};

#[cfg(not(unix))]
use anyhow::bail;
#[cfg(unix)]
use anyhow::Context;
use anyhow::Result;

#[cfg(unix)]
use super::{horch_command, run_horch_quiet};
use crate::messaging::brief::Brief;
#[cfg(unix)]
use crate::messaging::message;
use crate::messaging::{broker, report};
use crate::roster::{HorchAccess, Teammate};
use crate::runtime::RuntimeContext;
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
    let worker_id = brief.worker_id.as_deref();
    broker::socket_for(&ctx.paths.state_root, teammate, worker_id, &brief.record_id)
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
fn pane_commands(
    ctx: &RuntimeContext,
    socket: &Path,
    env: &[(String, String)],
) -> broker::Commands {
    let (horch, env) = (ctx.bins.horch_exe.clone(), env.to_vec());
    let run = move |args: &[String]| {
        horch_command(&horch, &env)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .with_context(|| format!("running {}", horch.display()))
    };
    broker::Commands {
        files: socket.with_extension("files"),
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
    let worker_id = brief.worker_id.as_deref();
    let socket = broker_socket(ctx, brief, teammate);
    let (Some(socket), Some(worker_id)) = (socket, worker_id) else {
        return Ok(None);
    };
    let own = broker::worktree_root(&socket).context("the broker socket has no worktree root")?;
    let roots = PaneRoots {
        own,
        group: group.map(Path::to_path_buf),
    };
    let opened = roots.folders().into_iter().map(OutsideRoot::open);
    let opened = opened.collect::<Result<Vec<_>>>()?;
    let ledger = ctx.paths.ledger_db.clone();
    let exec = broker::PaneExecutor {
        commands: pane_commands(ctx, &socket, env),
        ledger: broker::LedgerExecutor {
            git: ctx.bins.harness.git.clone(),
            evidence_root: ledger.with_file_name("evidence"),
            hooks: broker::hooks_dir(&socket).context("the broker socket has no folder")?,
            worktrees: Some(roots),
            env: std::sync::Arc::new(crate::runtime::ProcessEnv),
            ledger,
        },
    };
    let identity = broker::Identity {
        worker_id: worker_id.to_string(),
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
