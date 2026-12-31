use std::cell::RefCell;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use horch_core::execution::store::ExecutionStore;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::procid::Identity;
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::taskledger::model::{RunStatus, WorkerKind};
use horch_core::taskledger::orchestrator::{self, By, Claim, Claimed, Holder, Seat};
use horch_core::taskledger::presence::{self, Evidence, Lock, Presence, Rival};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::workers::{self, Worker};
use horch_core::taskledger::{catch_up, outbox, Store};
use horch_core::workspace::PaneHost;

use super::recipes::PaneIdentity;
use super::taskledger::{project_root, resolve_run, RunArg};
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
    if matches!(claim.claimed, Claimed::Changed(_) | Claimed::Unchanged) {
        record_claimed_launch(&mut store, &run.run_id, launch)?;
    }
    report_launch(run, &claim.claimed, launch.respawn.is_some())?;
    Ok(claim.digest.is_some().then(|| run.clone()))
}

fn record_claimed_launch(store: &mut Store, run_id: &str, launch: &Launch<'_>) -> Result<()> {
    let run = runs::get(store.conn(), run_id)?;
    let Some(worker_id) = run.orchestrator_worker_id.as_deref() else {
        return Ok(());
    };
    if run.workspace_id.as_deref() == Some(launch.workspace)
        && run.status == RunStatus::Active.as_str()
        && launch.identity.record_id.is_some()
    {
        record_launch_identity(store, worker_id, launch.identity, None)?;
    }
    Ok(())
}

pub(super) fn record_launch_identity(
    store: &mut Store,
    worker_id: &str,
    identity: &PaneIdentity,
    transcript_path: Option<&str>,
) -> Result<()> {
    if let Some(record_id) = identity.record_id.as_deref() {
        store.immediate(|tx| {
            tx.execute(
                "UPDATE workers SET session_id = NULL, transcript_path = NULL
                 WHERE worker_id = ?1 AND legacy_record_id IS NOT ?2 AND session_id IS NOT ?3",
                rusqlite::params![worker_id, record_id, identity.session_id],
            )?;
            workers::set_record(tx, worker_id, record_id)
        })?;
    }
    workers::update_session(
        store.conn(),
        worker_id,
        identity.session_id.as_deref(),
        transcript_path,
    )?;
    Ok(())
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
    with_evidence(ctx, |evidence| take_on(ctx, store, run, seat, evidence))
}

fn take_on(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    seat: &Seat,
    evidence: &dyn Evidence,
) -> Result<Claim> {
    let mut known = KnownPanes {
        evidence,
        answers: Vec::new(),
        unanswered: RefCell::new(None),
    };
    loop {
        let claim = store.immediate(|tx| {
            let claim = orchestrator::claim_on(tx, &run.run_id, seat, &known)?;
            if known.unanswered.borrow().is_some() {
                bail!("the pane of the old orchestrator is not looked up yet");
            }
            if matches!(claim.claimed, Claimed::Changed(_)) {
                own_holder(ctx, seat.workspace)?;
            }
            Ok(claim)
        });
        let Some(orchestrator) = known.unanswered.take() else {
            return claim;
        };
        let is_open = evidence.pane_open(&orchestrator);
        known.answers.push((PanePlace::of(&orchestrator), is_open));
    }
}

#[derive(PartialEq)]
struct PanePlace {
    backend: Backend,
    workspace: Option<String>,
    pane: Option<String>,
}

impl PanePlace {
    fn of(w: &Worker) -> PanePlace {
        PanePlace {
            backend: w.backend,
            workspace: w.workspace_id.clone(),
            pane: w.pane_id.clone(),
        }
    }
}

struct KnownPanes<'a> {
    evidence: &'a dyn Evidence,
    answers: Vec<(PanePlace, Option<bool>)>,
    unanswered: RefCell<Option<Worker>>,
}

impl Evidence for KnownPanes<'_> {
    fn lock(&self, workspace: &str) -> Lock {
        self.evidence.lock(workspace)
    }

    fn process(&self, pid: u32, started: Option<u64>) -> Identity {
        self.evidence.process(pid, started)
    }

    fn pane_open(&self, orchestrator: &Worker) -> Option<bool> {
        let place = PanePlace::of(orchestrator);
        match self.answers.iter().find(|(asked, _)| *asked == place) {
            Some((_, is_open)) => *is_open,
            None => {
                self.unanswered.replace(Some(orchestrator.clone()));
                None
            }
        }
    }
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

pub(super) fn is_worker(ctx: &RuntimeContext, store: &Store) -> Result<bool> {
    let role = ctx.worker.as_ref().and_then(|w| w.role.as_deref());
    if role.is_some_and(|r| r != orchestrator::ROLE) {
        return Ok(true);
    }
    let row = ctx
        .worker
        .as_ref()
        .and_then(|w| w.worker_id.as_deref())
        .map(|id| workers::find(store.conn(), id))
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::WorkerStatus;
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::workers::NewWorker;

    use super::*;

    #[test]
    fn orchestrator_with_worker_id_is_never_classified_as_a_worker() {
        let (_dir, mut ctx, store, run) = run_with_an_unclear_orchestrator();
        ctx.worker = Some(horch_core::runtime::WorkerEnv {
            role: Some(orchestrator::ROLE.into()),
            worker_id: run.orchestrator_worker_id,
            ..Default::default()
        });
        assert!(!is_worker(&ctx, &store).unwrap());
        assert_eq!(super::super::taskledger::worker_id_opt(&ctx), None);
        ctx.worker.as_mut().unwrap().role = None;
        assert!(!is_worker(&ctx, &store).unwrap());
        assert_eq!(super::super::taskledger::worker_id_opt(&ctx), None);
    }

    struct AnotherWriterDuringThePaneQuestion {
        ledger: PathBuf,
        is_open: Option<bool>,
        writes: RefCell<Vec<Result<()>>>,
    }

    impl Evidence for AnotherWriterDuringThePaneQuestion {
        fn lock(&self, _: &str) -> Lock {
            Lock::Free
        }

        fn process(&self, _: u32, _: Option<u64>) -> Identity {
            Identity::Unknown
        }

        fn pane_open(&self, _: &Worker) -> Option<bool> {
            let write = Store::open(&self.ledger).and_then(|mut other| {
                other.wait_for_lock(Duration::from_secs(1))?;
                other.immediate(|_| Ok(()))
            });
            self.writes.borrow_mut().push(write);
            self.is_open
        }
    }

    fn run_with_an_unclear_orchestrator() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let ledger = dir.path().join("ledger.sqlite3");
        let env = MapEnv::new("/")
            .with(
                "HORCH_STATE_DIR",
                &dir.path().join("state").to_string_lossy(),
            )
            .with("HORCH_LEDGER_DB", &ledger.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let mut store = Store::open(&ledger).unwrap();
        let run = store.immediate(|tx| {
            let new = NewRun {
                slug: "r1".into(),
                workspace_id: Some("w1".into()),
                ..Default::default()
            };
            let run = runs::create(tx, Path::new("/repo"), &new)?;
            let orchestrator = NewWorker {
                run_id: run.run_id.clone(),
                kind: Some(WorkerKind::Orchestrator),
                persona: "orchestrator".into(),
                workspace_id: Some("w1".into()),
                ..Default::default()
            };
            let id = workers::insert(tx, &orchestrator)?;
            tx.execute(
                "UPDATE workers SET status = ?2, agent_pid = 4242 WHERE worker_id = ?1",
                [id.as_str(), WorkerStatus::Working.as_str()],
            )?;
            runs::set_orchestrator(tx, &run.run_id, &id)?;
            runs::get(tx, &run.run_id)
        });
        (dir, ctx, store, run.unwrap())
    }

    fn claim_from_w2(by: By, is_open: Option<bool>) -> (Claimed, Option<String>) {
        let (_dir, ctx, mut store, run) = run_with_an_unclear_orchestrator();
        let evidence = AnotherWriterDuringThePaneQuestion {
            ledger: store.path().to_path_buf(),
            is_open,
            writes: RefCell::default(),
        };
        let seat = Seat {
            workspace: "w2",
            pane: Some("p2"),
            backend: ctx.herdr.backend,
            state_root: &ctx.paths.state_root,
            by,
        };
        let claim = take_on(&ctx, &mut store, &run, &seat, &evidence).unwrap();
        let writes = evidence.writes.into_inner();
        assert_eq!(writes.len(), 1, "horch asks for the pane 1 time");
        for write in writes {
            write.expect("another writer waits for the pane question");
        }
        let run = runs::get(store.conn(), &run.run_id).unwrap();
        (claim.claimed, run.workspace_id)
    }

    #[test]
    fn another_writer_does_not_wait_while_a_claim_asks_for_the_pane_of_the_old_orchestrator() {
        let (claimed, workspace) = claim_from_w2(By::Command, Some(false));
        assert!(matches!(claimed, Claimed::Changed(_)), "{claimed:?}");
        assert_eq!(workspace.as_deref(), Some("w2"));
    }

    #[test]
    fn a_claim_of_the_operator_uses_the_answer_about_the_pane() {
        let (claimed, _) = claim_from_w2(By::Operator, Some(false));
        let Claimed::Changed(text) = claimed else {
            panic!("{claimed:?}");
        };
        assert!(!text.contains("horch cannot tell"), "{text}");
    }

    #[test]
    fn a_pane_that_is_open_or_unknown_keeps_the_run_from_a_command() {
        for is_open in [Some(true), None] {
            let (claimed, workspace) = claim_from_w2(By::Command, is_open);
            assert!(matches!(claimed, Claimed::Unjudged(_)), "{claimed:?}");
            assert_eq!(workspace.as_deref(), Some("w1"));
        }
    }
}
