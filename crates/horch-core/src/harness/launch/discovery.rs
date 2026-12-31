use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

use super::DiscoveryTarget;
use crate::execution::store::ExecutionStore;
use crate::harness::{codex, HarnessKind};
use crate::ids::WorkspaceId;
use crate::messaging::delivery::{self, Readiness, Timing};
use crate::messaging::mailbox::Mailbox;
use crate::messaging::post::{self, EventBy, Line, Sender};
use crate::runtime::RuntimeContext;
use crate::taskledger::{workers, Store};
use crate::telemetry::readers::{locate, Located};
use crate::usage::Locations;
use crate::workspace::client::WorkspaceClient;
use crate::workspace::host::PaneHost;
use crate::workspace::paneshell::shell_word;

pub(crate) struct Discovery {
    done: Arc<AtomicBool>,
}

impl Discovery {
    pub(crate) fn stop(&self) {
        self.done.store(true, Ordering::Relaxed);
    }
}

const POLL_SCHEDULE: [Duration; 62] = {
    let mut schedule = [Duration::from_secs(3); 62];
    schedule[0] = Duration::from_millis(500);
    schedule[1] = Duration::from_secs(1);
    schedule[2] = Duration::from_secs(2);
    schedule
};

#[derive(Clone, Copy)]
struct Search<'a> {
    ctx: &'a RuntimeContext,
    agent: HarnessKind,
    herdr: &'a PaneHost,
    pane: &'a str,
    ledger: &'a ExecutionStore,
    workdir: &'a Path,
    since: SystemTime,
    sessions_dir: Option<&'a Path>,
}

fn discover_once(search: &Search<'_>, record_id: &str) -> Result<Option<String>> {
    let Search {
        ctx,
        agent,
        herdr,
        pane,
        ledger,
        workdir,
        since,
        sessions_dir,
    } = *search;
    let reported = (herdr.backend() != crate::runtime::Backend::Hc && !pane.is_empty())
        .then(|| herdr.pane_get(pane).ok())
        .flatten()
        .and_then(|p| p.agent_session_id());
    if reported.is_some() {
        return Ok(reported);
    }
    let candidates = if agent == HarnessKind::Codex {
        codex::find_launch_rollouts(
            &crate::usage::Locations::from_context(ctx).codex_sessions,
            &workdir.to_string_lossy(),
            since,
            record_id,
        )
        .into_iter()
        .map(|c| c.session_id)
        .collect::<Vec<_>>()
    } else {
        agent
            .adapter()
            .discover_sessions(ctx, workdir, since, sessions_dir)
    };
    for id in candidates {
        if !ledger.has_session(&id)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

fn first_session(rounds: impl Iterator<Item = Result<Option<String>>>) -> Result<Option<String>> {
    let mut last = Ok(None);
    for round in rounds {
        last = round;
        if matches!(last, Ok(Some(_))) {
            break;
        }
    }
    last
}

pub fn discover_now(
    ctx: &RuntimeContext,
    mailbox: &Mailbox,
    role: &str,
    record_id: &str,
) -> Result<()> {
    let ledger = ExecutionStore::open_in(ctx)?;
    let record = ledger.get(record_id)?;
    let brief = mailbox.recorded_brief(&record)?;
    let agent = brief.agent()?;
    if !agent.adapter().capabilities().discovers_session() || brief.session.is_resume() {
        return Ok(());
    }
    if record.session_id.is_none() {
        discover_into_ledger(ctx, &ledger, mailbox, role, record_id, (agent, &brief))?;
    }
    Ok(())
}

fn discover_into_ledger(
    ctx: &RuntimeContext,
    ledger: &ExecutionStore,
    mailbox: &Mailbox,
    role: &str,
    record_id: &str,
    (agent, brief): (HarnessKind, &crate::messaging::brief::Brief),
) -> Result<()> {
    let marker = mailbox.launch_marker_read_path(role);
    let since = std::fs::metadata(&marker).and_then(|m| m.modified())?;
    let sessions_dir = marker_sessions_dir(&marker);
    let herdr = PaneHost::of(ctx);
    let pane = ctx
        .herdr
        .pane
        .as_ref()
        .map(|p| p.to_string())
        .unwrap_or_default();
    let workdir = PathBuf::from(brief.workdir_or_project());
    if let Some(session_id) = discover_once(
        &Search {
            ctx,
            agent,
            herdr: &herdr,
            pane: &pane,
            ledger,
            workdir: &workdir,
            since,
            sessions_dir: sessions_dir.as_deref(),
        },
        record_id,
    )? {
        ledger.set_session(record_id, &session_id)?;
        record_worker_session(ctx, agent, record_id, &session_id);
        let _ = std::fs::remove_file(&marker);
    }
    Ok(())
}

fn marker_contents(sessions_dir: Option<&Path>) -> String {
    sessions_dir
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn marker_sessions_dir(marker: &Path) -> Option<PathBuf> {
    std::fs::read_to_string(marker)
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub(super) fn start_typed_prompt(
    ctx: &RuntimeContext,
    role: &str,
    prompt: &str,
    target: Option<&DiscoveryTarget<'_>>,
) {
    let ledger = target.and_then(|t| {
        ExecutionStore::open_in(ctx)
            .ok()
            .map(|l| (l, t.record_id.to_string()))
    });
    let herdr = PaneHost::of(ctx);
    let role = role.to_string();
    let prompt = prompt.to_string();
    let pane = ctx.herdr.pane.as_ref().map(|p| p.to_string());
    let workspace = target.map(|t| t.mailbox.workspace_id().to_string());
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let ledger = ledger.as_ref().map(|(l, id)| (l, id.as_str()));
        let tell_orchestrator = |line: &str| -> Result<()> {
            let workspace = workspace
                .as_deref()
                .context("the workspace of this worker is unknown")?;
            let line = Line {
                from: Sender::Role(&role),
                to: "orchestrator",
                text: line,
                event: EventBy::Post,
            };
            post::send(&ctx.in_workspace(Some(WorkspaceId::new(workspace)?)), &line).map(|_| ())
        };
        type_resumed_prompt(
            &herdr,
            pane.as_deref(),
            &prompt,
            &role,
            ledger,
            &tell_orchestrator,
            &Readiness::DEFAULT,
            &Timing::DEFAULT,
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn type_resumed_prompt(
    ws: &dyn WorkspaceClient,
    pane: Option<&str>,
    prompt: &str,
    role: &str,
    ledger: Option<(&ExecutionStore, &str)>,
    tell_orchestrator: &dyn Fn(&str) -> Result<()>,
    wait: &Readiness,
    timing: &Timing,
) -> bool {
    let result = match pane {
        Some(pane) => delivery::deliver_when_idle(ws, pane, prompt, wait, timing),
        None => Err(anyhow::anyhow!(
            "not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset), so the resumed task cannot be typed"
        )),
    };
    let Err(e) = result else {
        return true;
    };
    let why = format!("resumed task not delivered: {e:#}");
    eprintln!("horch worker[{role}]: {why}");
    if let Some((ledger, record_id)) = ledger {
        if let Err(e) = ledger.append(record_id, "note", &why) {
            eprintln!("horch worker[{role}]: recording the failure failed: {e:#}");
        }
    }
    let line = format!(
        "[{role}] BLOCKED: My resumed task did not reach my pane. Reason: {e:#}. \
         Tell me to claim it again with horch tell {} \"Run horch ledger claim.\".",
        shell_word(role)
    );
    if let Err(e) = tell_orchestrator(&line) {
        eprintln!("horch worker[{role}]: telling the orchestrator failed: {e:#}");
    }
    false
}

pub(super) fn start_discovery(
    ctx: &RuntimeContext,
    role: &str,
    agent: HarnessKind,
    target: &DiscoveryTarget<'_>,
    sessions_dir: Option<PathBuf>,
) -> Result<Discovery> {
    let marker = target.mailbox.launch_marker(role);
    std::fs::write(&marker, marker_contents(sessions_dir.as_deref()))
        .with_context(|| format!("writing launch marker {}", marker.display()))?;
    let since = std::fs::metadata(&marker)
        .and_then(|m| m.modified())
        .unwrap_or_else(|_| SystemTime::now());

    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let pane = ctx
        .herdr
        .pane
        .as_ref()
        .map(|p| p.to_string())
        .unwrap_or_default();
    let log_path = target.mailbox.harvest_log(role);
    let role = role.to_string();
    let record_id = target.record_id.to_string();
    let workdir = PathBuf::from(target.workdir);
    let ledger = ExecutionStore::open_in(ctx)?;
    let herdr = PaneHost::of(ctx);
    let ctx = ctx.clone();

    std::thread::spawn(move || {
        let search = Search {
            ctx: &ctx,
            agent,
            herdr: &herdr,
            pane: &pane,
            ledger: &ledger,
            workdir: &workdir,
            since,
            sessions_dir: sessions_dir.as_deref(),
        };
        let rounds = POLL_SCHEDULE.into_iter().map_while(|delay| {
            std::thread::sleep(delay);
            let is_stopped = flag.load(Ordering::Relaxed);
            (!is_stopped).then(|| discover_once(&search, &record_id))
        });
        let cause = match first_session(rounds) {
            Ok(Some(session_id)) => {
                if let Err(e) = ledger.set_session(&record_id, &session_id) {
                    eprintln!("horch worker[{role}]: recording session id failed: {e:#}");
                    return;
                }
                record_worker_session(&ctx, agent, &record_id, &session_id);
                let _ = std::fs::remove_file(&marker);
                return;
            }
            _ if flag.load(Ordering::Relaxed) => return,
            Ok(None) => String::new(),
            Err(e) => format!(". horch could not read the sessions of other workers: {e:#}"),
        };
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = writeln!(
                file,
                "horch worker[{role}]: could not capture the {agent} session id \
                 (resume disabled for this session){cause}"
            );
        }
    });

    Ok(Discovery { done })
}

fn record_worker_session(
    ctx: &RuntimeContext,
    agent: HarnessKind,
    record_id: &str,
    session_id: &str,
) {
    if ctx.paths.ledger_db.as_os_str().is_empty() {
        return;
    }
    if let Err(e) = persist_worker_session(ctx, agent, record_id, session_id) {
        eprintln!("horch: recording the worker session for {record_id} failed: {e:#}");
    }
}

fn persist_worker_session(
    ctx: &RuntimeContext,
    agent: HarnessKind,
    record_id: &str,
    session_id: &str,
) -> Result<()> {
    let store = Store::open(&ctx.paths.ledger_db)?;
    let worker = workers::find_by_record(store.conn(), record_id)?;
    let fallback = ctx.worker.as_ref().and_then(|env| env.worker_id.as_deref());
    let Some(worker_id) = worker
        .as_ref()
        .map(|row| row.worker_id.as_str())
        .or(fallback)
    else {
        return Ok(());
    };
    let transcript = match locate(&Locations::from_context(ctx), agent.as_str(), session_id) {
        Ok(Located::Files(files)) => files.into_iter().next(),
        _ => None,
    };
    let transcript = transcript.as_deref().map(Path::to_string_lossy);
    workers::update_session(
        store.conn(),
        worker_id,
        Some(session_id),
        transcript.as_deref(),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
