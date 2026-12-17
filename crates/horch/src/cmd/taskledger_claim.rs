use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use horch_core::execution::store::ExecutionStore;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::model::{RunStatus, WorkerKind};
use horch_core::taskledger::orchestrator::{self, By, Claim, Claimed, Holder, Seat};
use horch_core::taskledger::presence::{self, Evidence, Lock, Presence, Rival};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::workers::{self, Worker};
use horch_core::taskledger::{catch_up, outbox, Store};
use horch_core::workspace::PaneHost;

use super::recipes::PaneIdentity;
use super::taskledger::{project_root, resolve_run, worker_id_opt, RunArg};
use super::taskledger_wake;
use crate::output;

const HOST_TIMEOUT: Duration = Duration::from_secs(5);

pub fn with_evidence<T>(ctx: &RuntimeContext, judge: impl FnOnce(&dyn Evidence) -> T) -> T {
    judge(&presence::Os {
        lock_dir: &orchestrator::lock_dir(&ctx.paths.ledger_db),
        pane_open: &|w| pane_open(ctx, w),
    })
}

fn pane_open(ctx: &RuntimeContext, w: &Worker) -> Option<bool> {
    let host = PaneHost::for_backend(ctx, w.backend).with_timeout(HOST_TIMEOUT);
    if w.pane_id.as_deref().is_some_and(|p| host.pane_ended(p)) {
        return Some(false);
    }
    let workspace = w.workspace_id.as_deref()?;
    let open = host.workspace_list().ok()?;
    Some(open.iter().any(|o| o.workspace_id == workspace))
}

pub struct Launch<'a> {
    pub root: &'a Path,
    pub workspace: &'a str,
    pub pane: &'a str,
    pub respawn: Option<&'a str>,
    pub identity: &'a PaneIdentity,
}

pub fn at_launch(ctx: &RuntimeContext, launch: &Launch) -> Result<Option<Run>> {
    let Some(mut store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(None);
    };
    if let Some(rival) = rivals(ctx, &store, launch.workspace, launch.pane)?.first() {
        bail!("{}", rival.text(launch.workspace));
    }
    let resumed_from = workspaces_of_session(ctx, launch.identity);
    let runs = orchestrator::launch_runs(
        store.conn(),
        launch.root,
        launch.workspace,
        &resumed_from,
        launch.respawn,
    )?;
    let run = match runs.as_slice() {
        [] => return Ok(None),
        [run] => run,
        left => {
            let line = with_evidence(ctx, |e| orchestrator::no_run_line(store.conn(), left, e))?;
            println!("{line}");
            return Ok(None);
        }
    };
    let seat = Seat {
        workspace: launch.workspace,
        pane: Some(launch.pane),
        backend: ctx.herdr.backend,
        state_root: &ctx.paths.state_root,
        by: By::Launch,
    };
    let claim = take(ctx, &mut store, run, &seat)?;
    report_launch(run, &claim.claimed, launch.respawn.is_some())?;
    Ok(claim.digest.is_some().then(|| run.clone()))
}

fn rivals(ctx: &RuntimeContext, store: &Store, workspace: &str, pane: &str) -> Result<Vec<Rival>> {
    with_evidence(ctx, |e| {
        presence::rivals_in(store.conn(), workspace, pane, e)
    })
}

pub fn refuse_beside_a_live_one(ctx: &RuntimeContext, workspace: &str, pane: &str) -> Result<()> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    for rival in rivals(ctx, &store, workspace, pane)? {
        match rival.held {
            Presence::Live(_) if rival.same_pane => {}
            Presence::Live(_) => bail!("{}", rival.text(workspace)),
            _ => eprintln!("horch: {}", rival.text(workspace)),
        }
    }
    Ok(())
}

fn report_launch(run: &Run, claimed: &Claimed, respawn: bool) -> Result<()> {
    let (text, held) = match claimed {
        Claimed::Unchanged => return Ok(()),
        Claimed::Changed(text) => {
            println!("{text}");
            return Ok(());
        }
        Claimed::Skipped {
            text,
            workspace,
            pid,
        } => (
            text,
            format!("is held in workspace {workspace} by PID {pid}"),
        ),
        Claimed::Unjudged(text) => (
            text,
            "is bound to a workspace whose orchestrator cannot be judged".into(),
        ),
    };
    println!("{text}");
    if respawn {
        bail!("the launch starts no orchestrator: run {} {held}", run.slug);
    }
    println!(
        "This orchestrator does not take run {}; it starts on its own run.",
        run.slug
    );
    Ok(())
}

fn workspaces_of_session(ctx: &RuntimeContext, identity: &PaneIdentity) -> Vec<String> {
    let Some(session) = identity.session_id.as_deref().filter(|_| identity.resume) else {
        return Vec::new();
    };
    let records = match ExecutionStore::open_in(ctx).and_then(|s| s.read()) {
        Ok(records) => records,
        Err(e) => {
            eprintln!("horch: the workspaces of session {session} are not known: {e:#}");
            return Vec::new();
        }
    };
    records
        .into_iter()
        .rev()
        .filter(|r| r.is_orchestrator() && r.session_id.as_deref() == Some(session))
        .filter_map(|r| r.workspace_id)
        .collect()
}

pub fn deliver_missed(ctx: &RuntimeContext, run: &Run) {
    match horch_core::taskledger::open(ctx) {
        Ok(store) => taskledger_wake::queue_run(ctx, &store, run),
        Err(e) => eprintln!("horch: the missed notices of run {} wait: {e:#}", run.slug),
    }
}

fn take(ctx: &RuntimeContext, store: &mut Store, run: &Run, seat: &Seat) -> Result<Claim> {
    with_evidence(ctx, |evidence| {
        store.immediate(|tx| {
            let claim = orchestrator::claim_on(tx, &run.run_id, seat, evidence)?;
            if matches!(claim.claimed, Claimed::Changed(_)) {
                own_holder(ctx, seat.workspace)?;
            }
            Ok(claim)
        })
    })
}

fn take_by_command(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    caller: &Caller,
    by: By,
) -> Result<Claimed> {
    let seat = Seat {
        workspace: &caller.workspace,
        pane: Some(&caller.pane),
        backend: ctx.herdr.backend,
        state_root: &ctx.paths.state_root,
        by,
    };
    let claim = take(ctx, store, run, &seat)?;
    if let Some(digest) = &claim.digest {
        taskledger_wake::drain_run(ctx, store, run, Some(digest));
    }
    Ok(claim.claimed)
}

pub fn own_holder(ctx: &RuntimeContext, workspace: &str) -> Result<Option<Holder>> {
    let dir = orchestrator::lock_dir(&ctx.paths.ledger_db);
    Ok(match orchestrator::lock_owner(&dir, workspace) {
        Lock::Held(h) => Some(h),
        Lock::Ended(_) => {
            drop(orchestrator::lock(&dir, workspace)?);
            None
        }
        Lock::Free | Lock::Unclear(_) | Lock::Foreign(_) => None,
    })
}

struct Caller {
    workspace: String,
    pane: String,
}

fn is_worker(ctx: &RuntimeContext, store: &Store) -> Result<bool> {
    let role = ctx.worker.as_ref().and_then(|w| w.role.as_deref());
    if role.is_some_and(|r| r != orchestrator::ROLE) {
        return Ok(true);
    }
    let row = worker_id_opt(ctx)
        .map(|id| workers::find(store.conn(), &id))
        .transpose()?
        .flatten();
    Ok(row.is_some_and(|w| w.kind == WorkerKind::Worker.as_str()))
}

fn orchestrator_pane(ctx: &RuntimeContext, store: &Store) -> Result<Option<Caller>> {
    if is_worker(ctx, store)? {
        return Ok(None);
    }
    let Some(pane) = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string()) else {
        return Ok(None);
    };
    let herdr = PaneHost::of(ctx).with_timeout(HOST_TIMEOUT);
    let mailbox = Mailbox::resolve_in(&herdr, ctx)?;
    let Some(registered) = mailbox.pane_for(orchestrator::ROLE) else {
        return Ok(None);
    };
    let same = pane == registered || herdr.pane_get(&pane).is_ok_and(|p| p.pane_id == registered);
    Ok(same.then(|| Caller {
        workspace: mailbox.workspace_id().to_string(),
        pane: registered,
    }))
}

pub fn claim_cmd(ctx: &RuntimeContext, store: &mut Store, key: String, by: By) -> Result<ExitCode> {
    let run = resolve_run(ctx, store, &RunArg { run: Some(key) })?;
    let caller = orchestrator_pane(ctx, store)?.context(
        "horch ledger run claim works only in the pane of an orchestrator. Start one with \
         horch fleet, or run horch register orchestrator in this pane",
    )?;
    if run.status != RunStatus::Active.as_str() {
        bail!(
            "run {} is {}, so no orchestrator takes it",
            run.slug,
            run.status
        );
    }
    match take_by_command(ctx, store, &run, &caller, by)? {
        Claimed::Changed(text) => output::println(&text),
        Claimed::Unchanged => output::println(&format!(
            "Run {} is already bound to this workspace, {}.",
            run.slug, caller.workspace
        )),
        Claimed::Skipped { text, .. } | Claimed::Unjudged(text) => bail!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn run_to_change(ctx: &RuntimeContext, store: &mut Store, arg: &RunArg) -> Result<Run> {
    let run = resolve_run(ctx, store, arg)?;
    keep_owned(ctx, store, &run);
    runs::get(store.conn(), &run.run_id)
}

pub fn keep_owned(ctx: &RuntimeContext, store: &mut Store, run: &Run) {
    match claim_if_gone(ctx, store, run) {
        Ok(Some(line)) => eprintln!("horch: {line}"),
        Ok(None) => {}
        Err(e) => eprintln!(
            "horch: this orchestrator does not take run {}: {e:#}",
            run.slug
        ),
    }
}

fn claim_if_gone(ctx: &RuntimeContext, store: &mut Store, run: &Run) -> Result<Option<String>> {
    if run.status != RunStatus::Active.as_str() || is_worker(ctx, store)? {
        return Ok(None);
    }
    let presence = with_evidence(ctx, |e| presence::of(store.conn(), run, e))?;
    if matches!(presence, Presence::Live(_)) {
        return Ok(None);
    }
    let Some(caller) = orchestrator_pane(ctx, store)? else {
        return Ok(None);
    };
    Ok(
        match take_by_command(ctx, store, run, &caller, By::Command)? {
            Claimed::Changed(text) | Claimed::Unjudged(text) => Some(text),
            Claimed::Unchanged | Claimed::Skipped { .. } => None,
        },
    )
}

pub fn at_register(ctx: &RuntimeContext) {
    if let Err(e) = keep_workspace_runs(ctx) {
        eprintln!("horch register: the runs of this workspace are not checked: {e:#}");
    }
}

fn keep_workspace_runs(ctx: &RuntimeContext) -> Result<()> {
    let Some(mut store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str());
    let own = runs::of_project(store.conn(), &project_root(ctx)?)?
        .into_iter()
        .filter(|r| workspace.is_some() && r.workspace_id.as_deref() == workspace);
    for run in own {
        keep_owned(ctx, &mut store, &run);
    }
    Ok(())
}

pub fn status_line(ctx: &RuntimeContext, store: &Store, run: &Run) -> Result<Option<String>> {
    let caller = ctx.herdr.workspace.as_ref().map(|w| w.as_str());
    with_evidence(ctx, |e| presence::status_line(store.conn(), run, caller, e))
}

pub fn notices_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    key: Option<String>,
    since: Option<&str>,
    as_json: bool,
) -> Result<ExitCode> {
    let run = resolve_run(ctx, store, &RunArg { run: key })?;
    let mut rows = outbox::of_run(store.conn(), &run.run_id)?;
    rows.retain(|r| {
        !catch_up::is_digest(&run, r) && since.is_none_or(|s| r.created_at.as_str() >= s)
    });
    if as_json {
        super::taskledger::json(&rows)?;
        return Ok(ExitCode::SUCCESS);
    }
    for r in &rows {
        output::println(&format!("{} {}", r.created_at, r.text));
    }
    output::println(&format!("{} notices of run {}.", rows.len(), run.slug));
    Ok(ExitCode::SUCCESS)
}
