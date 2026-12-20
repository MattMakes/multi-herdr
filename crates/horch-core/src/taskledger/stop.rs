use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use rusqlite::{params, Connection};
use serde::Serialize;

use super::model::{
    Actor, EventKind, StopRequester, StopResult, StopSignal, StopTarget, WorkerKind, WorkerStatus,
};
use super::store::Store;
use super::tasks;
use super::util::{self, About};
use super::workers::{self, Worker};
use crate::procid;

pub trait Panes {
    fn exists(&self, pane: &str) -> bool;
    fn close(&self, pane: &str) -> Result<()>;
    fn exists_on(&self, backend: crate::runtime::Backend, pane: &str) -> bool {
        let _ = backend;
        self.exists(pane)
    }
    fn close_on(&self, backend: crate::runtime::Backend, pane: &str) -> Result<()> {
        let _ = backend;
        self.close(pane)
    }
}

pub trait Processes {
    fn is_same(&self, pid: u32, started: u64) -> bool;
    fn exists(&self, pid: u32) -> bool;
    fn stop_same(&self, pid: u32, started: u64, how: procid::Stop) -> bool;
}

pub struct Os;

impl Processes for Os {
    fn is_same(&self, pid: u32, started: u64) -> bool {
        procid::is_same(pid, started)
    }

    fn exists(&self, pid: u32) -> bool {
        crate::fsx::pid_alive(pid)
    }

    fn stop_same(&self, pid: u32, started: u64, how: procid::Stop) -> bool {
        procid::stop_same(pid, started, how)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StopStep {
    pub target: String,
    pub pid: Option<i64>,
    pub signal: Option<String>,
    pub pane_id: Option<String>,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StopReport {
    pub worker_id: String,
    pub role: Option<String>,
    pub steps: Vec<StopStep>,
    pub requeued: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct StopOptions {
    pub grace: Duration,
    pub poll: Duration,
    pub final_status: WorkerStatus,
}

impl Default for StopOptions {
    fn default() -> Self {
        StopOptions {
            grace: Duration::from_secs(10),
            poll: Duration::from_millis(100),
            final_status: WorkerStatus::Stopped,
        }
    }
}

fn record(
    conn: &Connection,
    w: &Worker,
    by: StopRequester,
    reason: &str,
    step: &StopStep,
    started: Option<i64>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO stops (worker_id, requested_by, reason, target, pid, pid_started, signal,
            pane_id, result, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            w.worker_id,
            by.as_str(),
            reason,
            step.target,
            step.pid,
            started,
            step.signal,
            step.pane_id,
            step.result,
            util::now()
        ],
    )?;
    Ok(())
}

impl From<StopRequester> for Actor {
    fn from(by: StopRequester) -> Actor {
        match by {
            StopRequester::Watchdog => Actor::Watchdog,
            StopRequester::SelfExit => Actor::Supervisor,
            StopRequester::Operator => Actor::Operator,
            StopRequester::Orchestrator => Actor::Orchestrator,
        }
    }
}

fn live_identity(
    procs: &dyn Processes,
    pid: Option<i64>,
    started: Option<i64>,
) -> Result<(u32, u64), StopResult> {
    let pid = pid
        .and_then(|p| u32::try_from(p).ok())
        .ok_or(StopResult::AlreadyGone)?;
    let started = started
        .and_then(|s| u64::try_from(s).ok())
        .ok_or(StopResult::NotSameProcess)?;
    if procs.is_same(pid, started) {
        return Ok((pid, started));
    }
    Err(if procs.exists(pid) {
        StopResult::NotSameProcess
    } else {
        StopResult::AlreadyGone
    })
}

fn wait_gone(procs: &dyn Processes, pid: u32, started: u64, opts: &StopOptions) -> bool {
    let until = Instant::now() + opts.grace;
    while Instant::now() < until {
        if !procs.is_same(pid, started) {
            return true;
        }
        std::thread::sleep(opts.poll);
    }
    !procs.is_same(pid, started)
}

fn signal_and_wait(
    procs: &dyn Processes,
    pid: u32,
    started: u64,
    opts: &StopOptions,
    step: &dyn Fn(Option<StopSignal>, StopResult) -> StopStep,
) -> Vec<StopStep> {
    let term_sent = procs.stop_same(pid, started, procid::Stop::Term);
    let mut steps = vec![step(
        Some(StopSignal::Term),
        if term_sent {
            StopResult::Sent
        } else {
            StopResult::NotSameProcess
        },
    )];
    if term_sent && !wait_gone(procs, pid, started, opts) {
        let sent = procs.stop_same(pid, started, procid::Stop::Kill);
        steps.push(step(
            Some(StopSignal::Kill),
            if sent {
                StopResult::Sent
            } else {
                StopResult::AlreadyGone
            },
        ));
    }
    steps
}

fn stop_process(
    procs: &dyn Processes,
    target: StopTarget,
    pid: Option<i64>,
    started: Option<i64>,
    opts: &StopOptions,
) -> Vec<StopStep> {
    let step = |signal: Option<StopSignal>, result: StopResult| StopStep {
        target: target.as_str().into(),
        pid,
        signal: signal.map(|s| s.as_str().into()),
        pane_id: None,
        result: result.as_str().into(),
    };
    match live_identity(procs, pid, started) {
        Err(result) => vec![step(None, result)],
        Ok((pid, started)) => signal_and_wait(procs, pid, started, opts, &step),
    }
}

fn check_stoppable(store: &Store, w: &Worker, by: StopRequester, reason: &str) -> Result<()> {
    if w.kind == WorkerKind::Orchestrator.as_str() {
        bail!("horch ledger stop does not stop the orchestrator; the operator does");
    }
    let here = util::host_name();
    if w.host.as_deref().is_some_and(|h| h != here) {
        let step = StopStep {
            target: StopTarget::Agent.as_str().into(),
            pid: w.agent_pid,
            signal: None,
            pane_id: None,
            result: StopResult::RefusedOtherHost.as_str().into(),
        };
        record(store.conn(), w, by, reason, &step, w.agent_started)?;
        bail!(
            "worker {} runs on host {}, not {here}: its PIDs mean nothing here",
            w.label(),
            w.host.as_deref().unwrap_or("?")
        );
    }
    Ok(())
}

fn requeue_if_held(
    conn: &Connection,
    task_id: &str,
    worker_id: &str,
    why: &str,
) -> Result<(tasks::Task, bool)> {
    let task = tasks::get(conn, task_id)?;
    let held = matches!(task.status.as_str(), "running" | "landing")
        && task.current_worker_id.as_deref() == Some(worker_id);
    if held {
        tasks::requeue(conn, task_id, why)?;
    }
    Ok((task, held))
}

fn end_row(
    store: &mut Store,
    w: &Worker,
    by: StopRequester,
    reason: &str,
    opts: &StopOptions,
) -> Result<Option<String>> {
    store.immediate(|tx| {
        let about = About {
            run: w.run_id.as_deref(),
            task: w.task_id.as_deref(),
            worker: Some(&w.worker_id),
        };
        workers::end(tx, &w.worker_id, opts.final_status, reason, None)?;
        util::event(
            tx,
            &about,
            by.into(),
            EventKind::Stopped,
            &format!("Stopping {}: {reason}", w.label()),
        )?;
        let Some(t) = &w.task_id else {
            return Ok(None);
        };
        let why = format!("{} was stopped: {reason}", w.label());
        let (task, held) = requeue_if_held(tx, t, &w.worker_id, &why)?;
        Ok(held.then(|| task.short()))
    })
}

fn stop_processes(
    store: &Store,
    w: &Worker,
    by: StopRequester,
    reason: &str,
    procs: &dyn Processes,
    opts: &StopOptions,
) -> Result<Vec<StopStep>> {
    let mut steps = Vec::new();
    for (target, pid, started) in [
        (StopTarget::Agent, w.agent_pid, w.agent_started),
        (
            StopTarget::Supervisor,
            w.supervisor_pid,
            w.supervisor_started,
        ),
    ] {
        for s in stop_process(procs, target, pid, started, opts) {
            record(store.conn(), w, by, reason, &s, started)?;
            steps.push(s);
        }
    }
    Ok(steps)
}

fn close_pane(
    panes: &dyn Panes,
    backend: crate::runtime::Backend,
    pane: Option<&String>,
) -> StopStep {
    let (pane_id, result) = match pane {
        Some(p) if panes.exists_on(backend, p) => (
            Some(p.clone()),
            if panes.close_on(backend, p).is_ok() {
                StopResult::PaneClosed
            } else {
                StopResult::Error
            },
        ),
        other => (other.cloned(), StopResult::AlreadyGone),
    };
    StopStep {
        target: StopTarget::Pane.as_str().into(),
        pid: None,
        signal: None,
        pane_id,
        result: result.as_str().into(),
    }
}

pub fn stop_worker(
    store: &mut Store,
    worker_id: &str,
    by: StopRequester,
    reason: &str,
    panes: &dyn Panes,
    procs: &dyn Processes,
    opts: &StopOptions,
) -> Result<StopReport> {
    let w = workers::get(store.conn(), worker_id)?;
    check_stoppable(store, &w, by, reason)?;
    let requeued = end_row(store, &w, by, reason, opts)?;
    let mut steps = stop_processes(store, &w, by, reason, procs, opts)?;
    let pane_step = close_pane(panes, w.backend, w.pane_id.as_ref());
    record(store.conn(), &w, by, reason, &pane_step, None)?;
    steps.push(pane_step);
    Ok(StopReport {
        worker_id: worker_id.to_string(),
        role: w.role.clone(),
        steps,
        requeued,
    })
}

pub const SELF_CLOSE_FAILED: &str =
    "horch done recorded the worker as finished but could not close its pane, so the supervisor ended the agent";

fn own_close_failed(
    conn: &Connection,
    worker_id: &str,
    pane_id: &str,
    since: &str,
) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM stops
         WHERE worker_id = ?1 AND requested_by = ?2 AND target = ?3 AND result = ?4
         AND (pane_id IS NULL OR pane_id = ?5) AND at >= ?6)",
        params![
            worker_id,
            StopRequester::SelfExit.as_str(),
            StopTarget::Pane.as_str(),
            StopResult::Error.as_str(),
            pane_id,
            since
        ],
        |r| r.get(0),
    )?)
}

pub fn end_agent_after_failed_close(
    store: &Store,
    worker_id: &str,
    child: Option<(u32, u64)>,
    pane_id: &str,
    since: &str,
    procs: &dyn Processes,
    opts: &StopOptions,
) -> Result<Vec<StopStep>> {
    let Some((pid, started)) = child else {
        return Ok(Vec::new());
    };
    let w = workers::get(store.conn(), worker_id)?;
    if w.status()?.is_live()
        || !procs.is_same(pid, started)
        || !own_close_failed(store.conn(), worker_id, pane_id, since)?
    {
        return Ok(Vec::new());
    }
    let started = Some(started as i64);
    let steps = stop_process(
        procs,
        StopTarget::Agent,
        Some(i64::from(pid)),
        started,
        opts,
    );
    for s in &steps {
        record(
            store.conn(),
            &w,
            StopRequester::SelfExit,
            SELF_CLOSE_FAILED,
            s,
            started,
        )?;
    }
    Ok(steps)
}

pub fn stop_cancelled(
    store: &mut Store,
    holders: &[String],
    reason: &str,
    panes: &dyn Panes,
    procs: &dyn Processes,
    opts: &StopOptions,
) -> Vec<(String, Result<StopReport>)> {
    holders
        .iter()
        .map(|w| {
            let r = stop_worker(
                store,
                w,
                StopRequester::Orchestrator,
                reason,
                panes,
                procs,
                opts,
            );
            (w.clone(), r)
        })
        .collect()
}

pub type Stopped = Vec<(String, Result<StopReport>)>;

pub fn hold_and_stop(
    store: &mut Store,
    task_id: &str,
    reason: &str,
    panes: &dyn Panes,
    procs: &dyn Processes,
    opts: &StopOptions,
) -> Result<(tasks::Task, Stopped)> {
    let (held, holder) = store.immediate(|tx| {
        let task = tasks::get(tx, task_id)?;
        Ok((tasks::hold(tx, &task, reason)?, task.current_worker_id))
    })?;
    let why = format!(
        "task held by the operator: {}",
        held.held_reason
            .as_deref()
            .and_then(|r| r.strip_prefix(super::model::HeldReason::OPERATOR_PREFIX))
            .unwrap_or_default()
    );
    let holders: Vec<String> = holder.into_iter().collect();
    let stops = stop_cancelled(store, &holders, &why, panes, procs, opts);
    Ok((held, stops))
}

#[cfg(test)]
pub(crate) mod test_processes {
    use std::cell::RefCell;

    use super::{procid, Processes};

    pub(crate) struct Scripted {
        pub(super) alive: RefCell<bool>,
        term_ok: bool,
        term_kills: bool,
        kill_ok: bool,
        pub(crate) sent: RefCell<Vec<procid::Stop>>,
        pub(crate) targets: RefCell<Vec<(u32, u64)>>,
    }
    impl Scripted {
        pub(crate) fn new(term_ok: bool, term_kills: bool, kill_ok: bool) -> Self {
            Scripted {
                alive: RefCell::new(true),
                term_ok,
                term_kills,
                kill_ok,
                sent: RefCell::new(vec![]),
                targets: RefCell::new(vec![]),
            }
        }
    }
    impl Processes for Scripted {
        fn is_same(&self, _: u32, started: u64) -> bool {
            started == 7 && *self.alive.borrow()
        }
        fn exists(&self, _: u32) -> bool {
            *self.alive.borrow()
        }
        fn stop_same(&self, pid: u32, started: u64, how: procid::Stop) -> bool {
            if !self.is_same(pid, started) {
                return false;
            }
            self.sent.borrow_mut().push(how);
            self.targets.borrow_mut().push((pid, started));
            let ok = match how {
                procid::Stop::Term => self.term_ok,
                procid::Stop::Kill => self.kill_ok,
            };
            if ok && (how == procid::Stop::Kill || self.term_kills) {
                *self.alive.borrow_mut() = false;
            }
            ok
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    use super::test_processes::Scripted;
    use super::*;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::workers::NewWorker;

    struct NoPanes;
    impl Panes for NoPanes {
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn close(&self, _: &str) -> Result<()> {
            Ok(())
        }
    }

    struct Stubborn {
        alive: RefCell<bool>,
        sent: RefCell<Vec<procid::Stop>>,
    }
    impl Processes for Stubborn {
        fn is_same(&self, _: u32, started: u64) -> bool {
            started == 7 && *self.alive.borrow()
        }
        fn exists(&self, _: u32) -> bool {
            *self.alive.borrow()
        }
        fn stop_same(&self, pid: u32, started: u64, how: procid::Stop) -> bool {
            if !self.is_same(pid, started) {
                return false;
            }
            self.sent.borrow_mut().push(how);
            if how == procid::Stop::Kill {
                *self.alive.borrow_mut() = false;
            }
            true
        }
    }

    fn worker(store: &mut Store, started: i64) -> String {
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "s".into(),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET agent_pid = 4000, agent_started = ?2, status = 'claiming'
                     WHERE worker_id = ?1",
                    params![id, started],
                )?;
                Ok(id)
            })
            .unwrap()
    }

    #[test]
    fn a_process_that_ignores_term_gets_kill_after_the_grace() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = worker(&mut s, 7);
        let procs = Stubborn {
            alive: RefCell::new(true),
            sent: RefCell::new(vec![]),
        };
        let opts = StopOptions {
            grace: Duration::from_millis(50),
            poll: Duration::from_millis(10),
            ..Default::default()
        };
        let r = stop_worker(
            &mut s,
            &id,
            StopRequester::Orchestrator,
            "test",
            &NoPanes,
            &procs,
            &opts,
        )
        .unwrap();
        assert_eq!(
            *procs.sent.borrow(),
            vec![procid::Stop::Term, procid::Stop::Kill]
        );
        let agent: Vec<&StopStep> = r.steps.iter().filter(|s| s.target == "agent").collect();
        assert_eq!(agent.len(), 2);
        assert_eq!(agent[1].signal.as_deref(), Some("KILL"));
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "stopped");
    }

    #[test]
    fn a_reused_pid_is_not_signalled() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = worker(&mut s, 8);
        let procs = Stubborn {
            alive: RefCell::new(true),
            sent: RefCell::new(vec![]),
        };
        let r = stop_worker(
            &mut s,
            &id,
            StopRequester::Orchestrator,
            "t",
            &NoPanes,
            &procs,
            &StopOptions::default(),
        )
        .unwrap();
        assert!(procs.sent.borrow().is_empty());
        assert_eq!(r.steps[0].result, "not_same_process");
    }

    struct Pane {
        exists: bool,
        close_ok: bool,
    }
    impl Panes for Pane {
        fn exists(&self, _: &str) -> bool {
            self.exists
        }
        fn close(&self, _: &str) -> Result<()> {
            if self.close_ok {
                Ok(())
            } else {
                bail!("herdr refused")
            }
        }
    }

    fn fast() -> StopOptions {
        StopOptions {
            grace: Duration::from_millis(30),
            poll: Duration::from_millis(5),
            ..Default::default()
        }
    }

    fn stop_with(
        s: &mut Store,
        id: &str,
        panes: &dyn Panes,
        procs: &dyn Processes,
    ) -> Result<StopReport> {
        stop_worker(
            s,
            id,
            StopRequester::Orchestrator,
            "t",
            panes,
            procs,
            &fast(),
        )
    }

    fn agent_steps(r: &StopReport) -> Vec<(Option<&str>, &str)> {
        r.steps
            .iter()
            .filter(|s| s.target == "agent")
            .map(|s| (s.signal.as_deref(), s.result.as_str()))
            .collect()
    }

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        (dir, s)
    }

    #[test]
    fn a_worker_without_a_pid_is_already_gone() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        s.conn()
            .execute("UPDATE workers SET agent_pid = NULL", [])
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(agent_steps(&r), vec![(None, "already_gone")]);
        assert!(procs.sent.borrow().is_empty());
    }

    #[test]
    fn a_worker_without_a_start_time_is_not_signalled() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        s.conn()
            .execute("UPDATE workers SET agent_started = NULL", [])
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(agent_steps(&r), vec![(None, "not_same_process")]);
        assert!(procs.sent.borrow().is_empty());
    }

    #[test]
    fn a_free_pid_is_already_gone() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, true, true);
        *procs.alive.borrow_mut() = false;
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(agent_steps(&r), vec![(None, "already_gone")]);
        assert!(procs.sent.borrow().is_empty());
    }

    #[test]
    fn a_refused_term_ends_the_process_steps() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(false, false, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(agent_steps(&r), vec![(Some("TERM"), "not_same_process")]);
        assert_eq!(*procs.sent.borrow(), vec![procid::Stop::Term]);
    }

    #[test]
    fn a_process_that_exits_on_term_gets_no_kill() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(agent_steps(&r), vec![(Some("TERM"), "sent")]);
        assert_eq!(*procs.sent.borrow(), vec![procid::Stop::Term]);
    }

    #[test]
    fn a_kill_that_finds_no_process_is_already_gone() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, false, false);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(
            agent_steps(&r),
            vec![(Some("TERM"), "sent"), (Some("KILL"), "already_gone")]
        );
    }

    #[test]
    fn every_step_leaves_a_stops_row() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        let rows: i64 = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM stops WHERE worker_id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows as usize, r.steps.len());
        let agent_pid: i64 = s
            .conn()
            .query_row(
                "SELECT pid_started FROM stops WHERE target = 'agent'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(agent_pid, 7);
    }

    fn after_done(failed_close: bool, status: &str) -> (tempfile::TempDir, Store, String) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("l.sqlite3");
        let mut s = Store::open(&db).unwrap();
        let id = worker(&mut s, 7);
        s.conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                params![id, status],
            )
            .unwrap();
        if failed_close {
            let refused = Err(anyhow::anyhow!("herdr is unreachable"));
            crate::taskledger::supervisor::closed_own_pane(&db, &id, "p1", &refused).unwrap();
            s.conn()
                .execute("UPDATE stops SET at = ?1", [SUPERVISOR_START])
                .unwrap();
        }
        (dir, s, id)
    }

    fn agent_rows(s: &Store) -> Vec<(String, String, String)> {
        let mut q = s
            .conn()
            .prepare("SELECT requested_by, signal, result FROM stops WHERE target = 'agent'")
            .unwrap();
        let rows = q
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    const SUPERVISOR_START: &str = "2026-01-02T00:00:00Z";

    fn failed_close_at(pane: Option<&str>, at: &str) -> (tempfile::TempDir, Store, String) {
        let (dir, s, id) = after_done(true, "done");
        s.conn()
            .execute("UPDATE stops SET pane_id = ?1, at = ?2", params![pane, at])
            .unwrap();
        (dir, s, id)
    }

    fn stop_after_launch(
        s: &Store,
        id: &str,
        procs: &Scripted,
        child: Option<(u32, u64)>,
    ) -> Vec<StopStep> {
        end_agent_after_failed_close(s, id, child, "p1", SUPERVISOR_START, procs, &fast()).unwrap()
    }

    fn assert_no_agent_stop(s: &Store, id: &str, child: Option<(u32, u64)>) {
        let procs = Scripted::new(true, true, true);
        assert!(stop_after_launch(s, id, &procs, child).is_empty());
        assert!(procs.sent.borrow().is_empty());
        assert!(agent_rows(s).is_empty());
    }

    #[test]
    fn failed_close_signals_the_supervisors_child_even_if_the_ledger_pid_differs() {
        let (_d, s, id) = failed_close_at(Some("p1"), SUPERVISOR_START);
        let procs = Scripted::new(true, true, true);
        stop_after_launch(&s, &id, &procs, Some((4001, 7)));
        assert_eq!(*procs.targets.borrow(), [(4001, 7)]);
        assert_eq!(*procs.sent.borrow(), [procid::Stop::Term]);
    }

    #[test]
    fn failed_close_without_a_known_child_leaves_no_agent_stop() {
        let (_d, s, id) = failed_close_at(Some("p1"), SUPERVISOR_START);
        assert_no_agent_stop(&s, &id, None);
    }

    #[test]
    fn failed_close_before_the_supervisor_start_leaves_no_agent_stop() {
        let (_d, s, id) = failed_close_at(Some("p1"), "2026-01-01T23:59:59Z");
        assert_no_agent_stop(&s, &id, Some((4000, 7)));
    }

    #[test]
    fn failed_close_at_the_supervisor_start_ends_the_child() {
        let (_d, s, id) = failed_close_at(Some("p1"), SUPERVISOR_START);
        let procs = Scripted::new(true, true, true);
        stop_after_launch(&s, &id, &procs, Some((4000, 7)));
        assert_eq!(*procs.sent.borrow(), [procid::Stop::Term]);
    }

    #[test]
    fn failed_close_of_another_pane_leaves_no_agent_stop() {
        let (_d, s, id) = failed_close_at(Some("other"), SUPERVISOR_START);
        assert_no_agent_stop(&s, &id, Some((4000, 7)));
    }

    #[test]
    fn failed_close_without_a_pane_id_ends_the_child() {
        let (_d, s, id) = failed_close_at(None, SUPERVISOR_START);
        let procs = Scripted::new(true, true, true);
        stop_after_launch(&s, &id, &procs, Some((4000, 7)));
        assert_eq!(*procs.sent.borrow(), [procid::Stop::Term]);
    }

    #[test]
    fn an_agent_left_running_after_a_failed_self_close_is_ended() {
        let (_d, s, id) = after_done(true, "done");
        let procs = Scripted::new(true, true, true);
        let steps = stop_after_launch(&s, &id, &procs, Some((4000, 7)));
        assert_eq!(*procs.sent.borrow(), vec![procid::Stop::Term]);
        assert_eq!(steps.len(), 1);
        assert_eq!(
            agent_rows(&s),
            [("self".to_string(), "TERM".to_string(), "sent".to_string())]
        );
        let again = stop_after_launch(&s, &id, &procs, Some((4000, 7)));
        assert!(again.is_empty(), "{again:?}");
        assert_eq!(agent_rows(&s).len(), 1);
    }

    #[test]
    fn a_deferred_pane_close_error_records_one_request_that_ends_the_agent() {
        let (_d, s, id) = after_done(true, "done");
        let count: i64 = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM stops WHERE worker_id = ?1 AND requested_by = 'self'
                 AND target = 'pane' AND pane_id = 'p1' AND result = 'error'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let procs = Scripted::new(true, true, true);
        stop_after_launch(&s, &id, &procs, Some((4000, 7)));
        assert_eq!(*procs.sent.borrow(), [procid::Stop::Term]);
    }

    #[test]
    fn an_agent_is_not_ended_while_its_worker_works_or_closed_its_pane() {
        for (failed_close, status) in [(false, "done"), (true, "working"), (true, "claiming")] {
            let (_d, s, id) = after_done(failed_close, status);
            let procs = Scripted::new(true, true, true);
            let steps = stop_after_launch(&s, &id, &procs, Some((4000, 7)));
            assert!(steps.is_empty(), "{status} {failed_close}: {steps:?}");
            assert!(procs.sent.borrow().is_empty(), "{status} {failed_close}");
            assert!(agent_rows(&s).is_empty(), "{status} {failed_close}");
        }
    }

    fn pane_step(r: &StopReport) -> &StopStep {
        r.steps.last().unwrap()
    }

    #[test]
    fn a_live_pane_is_closed() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        workers::set_pane(s.conn(), &id, "p1").unwrap();
        let procs = Scripted::new(true, true, true);
        let panes = Pane {
            exists: true,
            close_ok: true,
        };
        let r = stop_with(&mut s, &id, &panes, &procs).unwrap();
        let p = pane_step(&r);
        assert_eq!(p.target, "pane");
        assert_eq!(p.pane_id.as_deref(), Some("p1"));
        assert_eq!(p.result, "pane_closed");
    }

    #[test]
    fn a_pane_that_will_not_close_is_an_error_step() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        workers::set_pane(s.conn(), &id, "p1").unwrap();
        let procs = Scripted::new(true, true, true);
        let panes = Pane {
            exists: true,
            close_ok: false,
        };
        let r = stop_with(&mut s, &id, &panes, &procs).unwrap();
        assert_eq!(pane_step(&r).result, "error");
        assert_eq!(pane_step(&r).pane_id.as_deref(), Some("p1"));
    }

    #[test]
    fn a_missing_pane_is_already_gone_and_keeps_its_id() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        workers::set_pane(s.conn(), &id, "p1").unwrap();
        let procs = Scripted::new(true, true, true);
        let panes = Pane {
            exists: false,
            close_ok: true,
        };
        let r = stop_with(&mut s, &id, &panes, &procs).unwrap();
        assert_eq!(pane_step(&r).result, "already_gone");
        assert_eq!(pane_step(&r).pane_id.as_deref(), Some("p1"));
    }

    #[test]
    fn a_worker_without_a_pane_is_already_gone() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(pane_step(&r).result, "already_gone");
        assert_eq!(pane_step(&r).pane_id, None);
    }

    #[test]
    fn the_orchestrator_is_not_stopped() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        s.conn()
            .execute("UPDATE workers SET kind = 'orchestrator'", [])
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let e = stop_with(&mut s, &id, &NoPanes, &procs).unwrap_err();
        assert_eq!(
            e.to_string(),
            "horch ledger stop does not stop the orchestrator; the operator does"
        );
        assert!(procs.sent.borrow().is_empty());
    }

    #[test]
    fn a_worker_of_another_host_is_refused_and_recorded() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        s.conn()
            .execute("UPDATE workers SET host = 'elsewhere.invalid'", [])
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let e = stop_with(&mut s, &id, &NoPanes, &procs).unwrap_err();
        let here = util::host_name();
        assert!(
            e.to_string().ends_with(&format!(
                "runs on host elsewhere.invalid, not {here}: its PIDs mean nothing here"
            )),
            "{e}"
        );
        assert!(procs.sent.borrow().is_empty());
        let result: String = s
            .conn()
            .query_row("SELECT result FROM stops", [], |r| r.get(0))
            .unwrap();
        assert_eq!(result, "refused_other_host");
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "claiming");
    }

    fn hold_task(s: &mut Store, worker: &str, holder: &str, status: &str) -> String {
        let run_id = workers::get(s.conn(), worker).unwrap().run_id.unwrap();
        let run = runs::get(s.conn(), &run_id).unwrap();
        let t = tasks::add(
            s.conn(),
            &run,
            &tasks::NewTask::work("T", "t.md", "opus"),
            Actor::Orchestrator,
        )
        .unwrap();
        s.conn()
            .execute(
                "UPDATE tasks SET status = ?2, current_worker_id = ?3 WHERE task_id = ?1",
                params![t.task_id, status, holder],
            )
            .unwrap();
        s.conn()
            .execute(
                "UPDATE workers SET task_id = ?2 WHERE worker_id = ?1",
                params![worker, t.task_id],
            )
            .unwrap();
        t.task_id
    }

    #[test]
    fn a_stop_queues_the_task_the_worker_held() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let task = hold_task(&mut s, &id, &id, "running");
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        let t = tasks::get(s.conn(), &task).unwrap();
        assert_eq!(t.status, "queued");
        assert_eq!(r.requeued, Some(t.short()));
    }

    #[test]
    fn fu_a02_a_hold_of_a_running_task_stops_its_worker_and_queues_it_held() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let task = hold_task(&mut s, &id, &id, "running");
        let procs = Scripted::new(true, true, true);
        let (held, stops) =
            hold_and_stop(&mut s, &task, "wait\nfor it", &NoPanes, &procs, &fast()).unwrap();
        assert_eq!(held.status, "queued");
        assert_eq!(held.held_reason.as_deref(), Some("operator: wait for it"));
        assert_eq!(held.current_worker_id, None);
        assert_eq!(stops.len(), 1);
        let (stopped, report) = &stops[0];
        assert_eq!(stopped, &id);
        let report = report.as_ref().unwrap();
        assert_eq!(report.requeued, None, "the hold is not a requeue");
        assert_eq!(agent_steps(report), [(Some("TERM"), "sent")]);
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "stopped");
        assert_eq!(event_actors(&s, "requeued"), Vec::<String>::new());
        assert_eq!(event_actors(&s, "blocked"), ["orchestrator"]);
    }

    #[test]
    fn fu_a02_a_refused_hold_stops_no_worker() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let task = hold_task(&mut s, &id, &id, "landing");
        let procs = Scripted::new(true, true, true);
        let err = hold_and_stop(&mut s, &task, "x", &NoPanes, &procs, &fast()).unwrap_err();
        assert!(err.to_string().contains("landing"), "{err}");
        assert!(procs.sent.borrow().is_empty());
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "claiming");
    }

    #[test]
    fn a_stop_leaves_a_task_that_another_worker_holds() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let run_id = workers::get(s.conn(), &id).unwrap().run_id.unwrap();
        let other = workers::insert(
            s.conn(),
            &NewWorker {
                run_id,
                persona: "opus".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let task = hold_task(&mut s, &id, &other, "running");
        let procs = Scripted::new(true, true, true);
        let r = stop_with(&mut s, &id, &NoPanes, &procs).unwrap();
        assert_eq!(tasks::get(s.conn(), &task).unwrap().status, "running");
        assert_eq!(r.requeued, None);
    }

    fn event_actors(s: &Store, kind: &str) -> Vec<String> {
        let mut q = s
            .conn()
            .prepare("SELECT actor FROM events WHERE kind = ?1 ORDER BY event_id")
            .unwrap();
        q.query_map([kind], |r| r.get(0))
            .unwrap()
            .map(|a| a.unwrap())
            .collect()
    }

    #[test]
    fn a_stop_names_its_requester_in_the_event() {
        for (by, actor) in [
            (StopRequester::Watchdog, "watchdog"),
            (StopRequester::SelfExit, "supervisor"),
            (StopRequester::Operator, "operator"),
            (StopRequester::Orchestrator, "orchestrator"),
        ] {
            let (_d, mut s) = open();
            let id = worker(&mut s, 7);
            let procs = Scripted::new(true, true, true);
            stop_worker(&mut s, &id, by, "t", &NoPanes, &procs, &fast()).unwrap();
            assert_eq!(event_actors(&s, "stopped"), vec![actor], "{by:?}");
        }
    }

    #[test]
    fn a_reap_ends_the_worker_incomplete_and_reports_the_persona() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let task = hold_task(&mut s, &id, &id, "running");
        let procs = Scripted::new(true, true, true);
        let r = reap(
            &mut s,
            &id,
            StopRequester::Watchdog,
            "silent",
            &NoPanes,
            &procs,
            Duration::from_millis(30),
        )
        .unwrap();
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "incomplete");
        assert_eq!(tasks::get(s.conn(), &task).unwrap().status, "queued");
        assert_eq!(r.persona.as_deref(), Some("opus"));
        assert_eq!(event_actors(&s, "reaped"), vec!["watchdog"]);
    }

    #[test]
    fn a_reap_by_the_operator_is_an_orchestrator_event_and_keeps_a_workers_persona() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        let procs = Scripted::new(true, true, true);
        let r = reap(
            &mut s,
            &id,
            StopRequester::Operator,
            "dead",
            &NoPanes,
            &procs,
            Duration::from_millis(30),
        )
        .unwrap();
        assert_eq!(r.persona.as_deref(), Some("opus"));
        assert_eq!(event_actors(&s, "reaped"), vec!["orchestrator"]);
    }

    #[test]
    fn a_finished_worker_is_not_reaped() {
        let (_d, mut s) = open();
        let id = worker(&mut s, 7);
        s.conn()
            .execute("UPDATE workers SET status = 'done'", [])
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let e = reap(
            &mut s,
            &id,
            StopRequester::Watchdog,
            "x",
            &NoPanes,
            &procs,
            Duration::from_millis(30),
        )
        .unwrap_err();
        assert!(e
            .to_string()
            .ends_with("is done; only a live or incomplete worker is reaped"));
    }

    fn claimed_task(s: &mut Store) -> (tasks::Task, String) {
        let id = worker(s, 7);
        s.immediate(|tx| {
            let w = workers::get(tx, &id)?;
            let run = runs::get(tx, w.run_id.as_deref().unwrap())?;
            tasks::add(
                tx,
                &run,
                &tasks::NewTask::work("t", "tickets/t.md", "opus"),
                Actor::Orchestrator,
            )?;
            tx.execute(
                "UPDATE workers SET supervisor_pid = 4001, supervisor_started = 7
                 WHERE worker_id = ?1",
                [&id],
            )?;
            let tasks::ClaimOutcome::Claimed(c) = tasks::claim(tx, &id)? else {
                bail!("the worker claims the task");
            };
            Ok((c.task, id.clone()))
        })
        .unwrap()
    }

    #[test]
    fn trf_36_a_cancel_stops_the_worker_by_its_pids_and_queues_nothing() {
        let (_d, mut s) = open();
        let (task, id) = claimed_task(&mut s);
        s.immediate(|tx| tasks::cancel(tx, &task, "not wanted"))
            .unwrap();
        let procs = Scripted::new(true, true, true);
        let r = stop_cancelled(
            &mut s,
            std::slice::from_ref(&id),
            "task cancelled: not wanted",
            &NoPanes,
            &procs,
            &fast(),
        );
        assert_eq!(r.len(), 1);
        let report = r[0].1.as_ref().unwrap();
        assert_eq!(report.requeued, None);
        assert_eq!(*procs.sent.borrow(), vec![procid::Stop::Term]);
        assert_eq!(agent_steps(report), vec![(Some("TERM"), "sent")]);
        assert_eq!(
            tasks::get(s.conn(), &task.task_id).unwrap().status,
            "cancelled"
        );
        assert_eq!(workers::get(s.conn(), &id).unwrap().status, "stopped");
        let requeues: i64 = s
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE kind = 'requeued'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(requeues, 0);
    }

    #[test]
    fn trf_36_a_worker_that_cannot_be_stopped_leaves_the_cancel_standing() {
        let (_d, mut s) = open();
        let (task, id) = claimed_task(&mut s);
        s.conn()
            .execute("UPDATE workers SET host = 'elsewhere'", [])
            .unwrap();
        s.immediate(|tx| tasks::cancel(tx, &task, "x")).unwrap();
        let procs = Scripted::new(true, true, true);
        let r = stop_cancelled(&mut s, &[id], "x", &NoPanes, &procs, &fast());
        let e = r[0].1.as_ref().unwrap_err();
        assert!(e.to_string().contains("runs on host elsewhere"), "{e}");
        assert!(procs.sent.borrow().is_empty());
        assert_eq!(
            tasks::get(s.conn(), &task.task_id).unwrap().status,
            "cancelled"
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReapReport {
    pub stop: StopReport,
    pub persona: Option<String>,
}

fn check_reapable(w: &Worker) -> Result<()> {
    let status = w.status()?;
    if !status.is_live() && status != WorkerStatus::Incomplete {
        bail!(
            "worker {} is {}; only a live or incomplete worker is reaped",
            w.label(),
            w.status
        );
    }
    Ok(())
}

fn reap_actor(by: StopRequester) -> Actor {
    if matches!(by, StopRequester::Watchdog) {
        Actor::Watchdog
    } else {
        Actor::Orchestrator
    }
}

pub fn reap(
    store: &mut Store,
    worker_id: &str,
    by: StopRequester,
    reason: &str,
    panes: &dyn Panes,
    procs: &dyn Processes,
    grace: Duration,
) -> Result<ReapReport> {
    let w = workers::get(store.conn(), worker_id)?;
    check_reapable(&w)?;
    let opts = StopOptions {
        grace,
        final_status: WorkerStatus::Incomplete,
        ..Default::default()
    };
    let stop = stop_worker(
        store,
        worker_id,
        by,
        &format!("dead: {reason}"),
        panes,
        procs,
        &opts,
    )?;
    let persona = match &w.task_id {
        Some(t) => {
            let (task, _) = store.immediate(|tx| requeue_if_held(tx, t, worker_id, reason))?;
            task.claimable_by
        }
        None => w.persona.clone(),
    };
    util::event(
        store.conn(),
        &About {
            run: w.run_id.as_deref(),
            task: w.task_id.as_deref(),
            worker: Some(worker_id),
        },
        reap_actor(by),
        EventKind::Reaped,
        &format!("{} reaped: {reason}", w.label()),
    )?;
    Ok(ReapReport { stop, persona })
}
