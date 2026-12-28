use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;

use super::model::WorkerStatus;
use super::orchestrator::{self, Holder};
use super::runs::{self, Run};
use super::workers::{self, Worker};
use crate::procid::Identity;
use crate::workspace::paneshell::shell_word;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lock {
    Free,
    Held(Holder),
    Ended(u32),
    Unclear(String),
    Foreign(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    Live(Holder),
    Gone(String),
    Unknown(String),
}

pub trait Evidence {
    fn lock(&self, workspace: &str) -> Lock;
    fn process(&self, pid: u32, started: Option<u64>) -> Identity;
    fn pane_open(&self, orchestrator: &Worker) -> Option<bool>;
}

pub struct Os<'a> {
    pub lock_dir: &'a Path,
    pub pane_open: &'a dyn Fn(&Worker) -> Option<bool>,
}

impl Evidence for Os<'_> {
    fn lock(&self, workspace: &str) -> Lock {
        orchestrator::lock_owner(self.lock_dir, workspace)
    }

    fn process(&self, pid: u32, started: Option<u64>) -> Identity {
        crate::procid::identity(pid, started)
    }

    fn pane_open(&self, orchestrator: &Worker) -> Option<bool> {
        (self.pane_open)(orchestrator)
    }
}

pub fn of(conn: &Connection, run: &Run, evidence: &dyn Evidence) -> Result<Presence> {
    let Some(workspace) = run.workspace_id.as_deref() else {
        return Ok(Presence::Gone("the run has no workspace".into()));
    };
    let orchestrator = row(conn, run)?;
    let judge = |doubt, ended| judged(conn, run, orchestrator.as_ref(), (doubt, ended), evidence);
    match evidence.lock(workspace) {
        Lock::Held(h) => Ok(Presence::Live(h)),
        Lock::Foreign(why) => Ok(Presence::Unknown(why)),
        Lock::Unclear(why) => judge(Some(why), None),
        Lock::Ended(pid) => judge(None, Some(pid)),
        Lock::Free => judge(None, None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rival {
    pub slug: String,
    pub held: Presence,
    pub same_pane: bool,
}

impl Rival {
    pub fn text(&self, workspace: &str) -> String {
        let slug = &self.slug;
        match &self.held {
            Presence::Live(h) => format!(
                "an orchestrator already runs in workspace {workspace} (PID {}) and has run \
                 {slug}; 1 workspace has 1 orchestrator",
                h.pid
            ),
            Presence::Unknown(why) | Presence::Gone(why) => format!(
                "run {slug} has an orchestrator in another pane of workspace {workspace}, and \
                 horch cannot tell whether it runs ({why}). Ask the operator. If it is gone, \
                 close its pane and start again"
            ),
        }
    }
}

pub fn rivals_in(
    conn: &Connection,
    workspace: &str,
    pane: &str,
    evidence: &dyn Evidence,
) -> Result<Vec<Rival>> {
    let mut rivals = Vec::new();
    for run in runs::active_in(conn, workspace)? {
        rivals.extend(rival(conn, &run, Some(pane), evidence)?);
    }
    Ok(rivals)
}

pub fn rival(
    conn: &Connection,
    run: &Run,
    pane: Option<&str>,
    evidence: &dyn Evidence,
) -> Result<Option<Rival>> {
    let Some(orchestrator) = row(conn, run)? else {
        return Ok(None);
    };
    let nobody = orchestrator.agent_pid.is_none() && orchestrator.pane_id.is_none();
    if nobody || orchestrator.agent_pid == Some(std::process::id().into()) {
        return Ok(None);
    }
    let same_pane = pane.is_some() && orchestrator.pane_id.as_deref() == pane;
    let held = judged(conn, run, Some(&orchestrator), (None, None), evidence)?;
    let free = match &held {
        Presence::Gone(_) => true,
        Presence::Unknown(_) => same_pane,
        Presence::Live(_) => false,
    };
    Ok((!free).then(|| Rival {
        slug: run.slug.clone(),
        held,
        same_pane,
    }))
}

fn row(conn: &Connection, run: &Run) -> Result<Option<Worker>> {
    Ok(run
        .orchestrator_worker_id
        .as_deref()
        .map(|id| workers::find(conn, id))
        .transpose()?
        .flatten())
}

fn judged(
    conn: &Connection,
    run: &Run,
    orchestrator: Option<&Worker>,
    (lock_doubt, lock_ended): (Option<String>, Option<u32>),
    evidence: &dyn Evidence,
) -> Result<Presence> {
    let by_process = orchestrator
        .map(|o| recorded(o, evidence))
        .transpose()?
        .flatten();
    let doubt = match (by_process, lock_doubt) {
        (Some(Presence::Live(h)), _) => return Ok(Presence::Live(h)),
        (Some(Presence::Gone(why)), None) => return Ok(Presence::Gone(why)),
        (Some(Presence::Unknown(why)), None) => Some(why),
        (_, lock_doubt) => lock_doubt,
    };
    if doubt.is_none() {
        if let Some(pid) = lock_ended {
            return Ok(Presence::Gone(format!(
                "PID {pid}, which held its lock, ended"
            )));
        }
        if let Some(at) = orchestrator::guard(conn, &run.run_id)?.stopped_at {
            return Ok(Presence::Gone(format!("its stop was recorded at {at}")));
        }
    }
    Ok(match orchestrator.and_then(|o| evidence.pane_open(o)) {
        Some(false) => Presence::Gone("its pane is closed".into()),
        _ => Presence::Unknown(
            doubt.unwrap_or_else(|| "no lock and no ledger row names its process".into()),
        ),
    })
}

fn recorded(orchestrator: &Worker, evidence: &dyn Evidence) -> Result<Option<Presence>> {
    let status = orchestrator.status()?;
    if !status.is_live() {
        return Ok(Some(Presence::Gone(format!("it ended as {status}"))));
    }
    if status == WorkerStatus::Spawning {
        return Ok(Some(Presence::Gone("its respawn did not start".into())));
    }
    let Some(pid) = orchestrator.agent_pid.and_then(|p| u32::try_from(p).ok()) else {
        return Ok(None);
    };
    let started = orchestrator
        .agent_started
        .and_then(|s| u64::try_from(s).ok());
    Ok(Some(match evidence.process(pid, started) {
        Identity::Same => Presence::Live(Holder { pid, started }),
        Identity::Gone => Presence::Gone(format!("its process, PID {pid}, ended")),
        Identity::Unknown => {
            Presence::Unknown(format!("the start time of its PID {pid} cannot be checked"))
        }
    }))
}

pub fn status_line(
    conn: &Connection,
    run: &Run,
    caller: Option<&str>,
    evidence: &dyn Evidence,
) -> Result<Option<String>> {
    if run.status != super::model::RunStatus::Active.as_str() {
        return Ok(None);
    }
    let take = format!("horch ledger run claim {}", shell_word(&run.slug));
    let Some(ws) = run.workspace_id.as_deref() else {
        return Ok(Some(format!(
            "Orchestrator: none, because the run has no workspace. Its notices wait. Take the run: {take}"
        )));
    };
    let presence = of(conn, run, evidence)?;
    let elsewhere = caller.is_some_and(|c| c != ws);
    Ok(match presence {
        Presence::Gone(why) => Some(format!(
            "Orchestrator: gone from workspace {ws} ({why}). Its notices wait. Take the run: {take}"
        )),
        Presence::Live(h) if elsewhere => Some(format!(
            "Orchestrator: it runs in workspace {ws} (PID {}), not in this one. When it ends, take the run: {take}",
            h.pid
        )),
        Presence::Unknown(why) if elsewhere => Some(format!(
            "Orchestrator: the run is bound to workspace {ws}, not to this one, and horch cannot tell whether its orchestrator runs ({why}). Ask the operator whether it is gone"
        )),
        _ => None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::Store;
    use std::cell::RefCell;
    use std::collections::HashMap;

    pub(crate) struct Facts {
        pub locks: RefCell<HashMap<String, Lock>>,
        pub process: Identity,
        pub pane: Option<bool>,
    }

    impl Facts {
        pub(crate) fn new() -> Facts {
            Facts {
                locks: RefCell::default(),
                process: Identity::Gone,
                pane: None,
            }
        }

        pub(crate) fn holding(self, workspace: &str, pid: u32) -> Facts {
            self.with(
                workspace,
                Lock::Held(Holder {
                    pid,
                    started: Some(1),
                }),
            )
        }

        pub(crate) fn with(self, workspace: &str, lock: Lock) -> Facts {
            self.locks.borrow_mut().insert(workspace.into(), lock);
            self
        }
    }

    impl Evidence for Facts {
        fn lock(&self, workspace: &str) -> Lock {
            self.locks
                .borrow()
                .get(workspace)
                .cloned()
                .unwrap_or(Lock::Free)
        }
        fn process(&self, _: u32, _: Option<u64>) -> Identity {
            self.process
        }
        fn pane_open(&self, _: &Worker) -> Option<bool> {
            self.pane
        }
    }

    fn world(status: &str, pid: Option<i64>) -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                let r = runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &workers::NewWorker {
                        run_id: r.run_id.clone(),
                        kind: Some(crate::taskledger::model::WorkerKind::Orchestrator),
                        persona: "orchestrator".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET status = ?2, agent_pid = ?3, agent_started = 1
                     WHERE worker_id = ?1",
                    rusqlite::params![id, status, pid],
                )?;
                runs::set_orchestrator(tx, &r.run_id, &id)?;
                runs::get(tx, &r.run_id)
            })
            .unwrap();
        (dir, store, run)
    }

    fn word(p: &Presence) -> &'static str {
        match p {
            Presence::Live(_) => "live",
            Presence::Gone(_) => "gone",
            Presence::Unknown(_) => "unknown",
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_command_to_take_a_run_quotes_the_run() {
        let (_dir, store, mut run) = world("working", None);
        run.slug = "a $(b) `c` d'e\nf".into();
        let mut facts = Facts::new();
        facts.pane = Some(false);
        let line = status_line(store.conn(), &run, None, &facts);
        let line = line.unwrap().unwrap();
        let command = "horch ledger run claim 'a $(b) `c` d'\\''e\nf'";
        assert!(line.ends_with(command), "{line}");
    }

    #[test]
    fn rb_04_presence_reads_the_lock_then_the_recorded_process_then_the_pane() {
        use Identity::{Gone, Same, Unknown};
        let held = Lock::Held(Holder {
            pid: 5,
            started: Some(1),
        });
        let unclear = Lock::Unclear("torn".into());
        let torn = || unclear.clone();
        let foreign = || Lock::Foreign("on other-mac".into());
        let pid = Some(4242);
        let cases = [
            ("working", pid, held.clone(), Gone, None, "live"),
            ("incomplete", pid, held, Gone, None, "live"),
            ("working", pid, foreign(), Gone, Some(false), "unknown"),
            ("incomplete", None, foreign(), Gone, Some(false), "unknown"),
            ("working", pid, torn(), Gone, Some(false), "gone"),
            ("working", pid, torn(), Gone, Some(true), "unknown"),
            ("working", pid, torn(), Gone, None, "unknown"),
            ("working", pid, torn(), Same, Some(false), "live"),
            ("working", None, torn(), Gone, Some(false), "gone"),
            ("spawning", None, torn(), Gone, Some(true), "unknown"),
            ("incomplete", pid, torn(), Gone, None, "unknown"),
            ("working", pid, Lock::Ended(5), Gone, Some(true), "gone"),
            ("working", pid, Lock::Free, Gone, Some(true), "gone"),
            ("working", pid, Lock::Free, Same, Some(false), "live"),
            ("working", pid, Lock::Free, Unknown, Some(true), "unknown"),
            ("working", pid, Lock::Free, Unknown, Some(false), "gone"),
            ("working", pid, Lock::Ended(5), Unknown, None, "unknown"),
            ("working", None, Lock::Ended(5), Same, Some(true), "gone"),
            ("working", None, Lock::Free, Same, Some(false), "gone"),
            ("working", None, Lock::Free, Same, Some(true), "unknown"),
            ("working", None, Lock::Free, Same, None, "unknown"),
            ("incomplete", None, Lock::Free, Same, Some(true), "gone"),
            ("spawning", None, Lock::Free, Same, Some(true), "gone"),
        ];
        for (status, pid, lock, process, pane, want) in cases {
            let (_dir, store, run) = world(status, pid);
            let case = format!("{status} {pid:?} {lock:?} {process:?} {pane:?}");
            let mut facts = Facts::new().with("w1", lock);
            (facts.process, facts.pane) = (process, pane);
            let got = of(store.conn(), &run, &facts).unwrap();
            assert_eq!(word(&got), want, "{case}: {got:?}");
        }
    }

    #[test]
    fn rb_f05_a_launch_in_the_same_workspace_meets_the_recorded_orchestrator() {
        use Identity::{Gone, Same, Unknown};
        let (other, own) = (Some(4242), Some(i64::from(std::process::id())));
        let cases = [
            ("working", other, Same, None, "p2", "live"),
            ("working", other, Same, None, "p1", "live"),
            ("working", other, Gone, None, "p2", ""),
            ("working", other, Unknown, Some(true), "p2", "unknown"),
            ("working", other, Unknown, Some(true), "p1", ""),
            ("working", other, Unknown, Some(false), "p2", ""),
            ("working", None, Same, Some(true), "p2", "unknown"),
            ("working", None, Same, Some(true), "p1", ""),
            ("working", own, Same, None, "p2", ""),
            ("spawning", None, Same, Some(true), "p2", ""),
            ("incomplete", other, Same, Some(true), "p2", ""),
        ];
        for (status, pid, process, pane, at, want) in cases {
            let (_dir, store, _run) = world(status, pid);
            let set = "UPDATE workers SET pane_id = 'p1'";
            store.conn().execute(set, []).unwrap();
            let mut facts = Facts::new().holding("w1", std::process::id());
            (facts.process, facts.pane) = (process, pane);
            let rivals = rivals_in(store.conn(), "w1", at, &facts).unwrap();
            let got = rivals.first().map_or("", |r| word(&r.held));
            assert_eq!(got, want, "{status} {pid:?} {process:?} {pane:?} {at}");
            assert!(rivals_in(store.conn(), "w2", at, &facts)
                .unwrap()
                .is_empty());
        }
    }

    #[test]
    fn rb_04_a_recorded_stop_counts_only_when_no_process_is_known() {
        let (_dir, store, run) = world("working", None);
        let facts = Facts::new();
        assert_eq!(word(&of(store.conn(), &run, &facts).unwrap()), "unknown");
        orchestrator::record_stop(store.conn(), &run.run_id).unwrap();
        assert_eq!(word(&of(store.conn(), &run, &facts).unwrap()), "gone");
        let live = Facts::new().holding("w1", 7);
        assert_eq!(word(&of(store.conn(), &run, &live).unwrap()), "live");
    }

    #[test]
    fn rb_07_status_names_the_claim_command_when_the_orchestrator_is_gone_or_elsewhere() {
        let (_dir, store, run) = world("working", Some(4242));
        let line = |facts: &Facts, caller| {
            status_line(store.conn(), &run, caller, facts)
                .unwrap()
                .unwrap_or_default()
        };
        let live = Facts::new().holding("w1", 7);
        assert_eq!(line(&live, Some("w1")), "");
        assert_eq!(line(&live, None), "");
        let other = line(&live, Some("w2"));
        assert!(other.contains("workspace w1 (PID 7)"), "{other}");
        assert!(other.ends_with("horch ledger run claim r1"), "{other}");
        for caller in [Some("w1"), Some("w2"), None] {
            let gone = line(&Facts::new(), caller);
            assert!(gone.contains("gone from workspace w1"), "{gone}");
            assert!(gone.ends_with("horch ledger run claim r1"), "{gone}");
            assert_eq!(gone.lines().count(), 1);
        }
        runs::close(
            store.conn(),
            &run.run_id,
            crate::taskledger::model::RunStatus::Done,
        )
        .unwrap();
        let closed = runs::get(store.conn(), &run.run_id).unwrap();
        assert_eq!(
            status_line(store.conn(), &closed, Some("w2"), &Facts::new()).unwrap(),
            None
        );
    }
}
