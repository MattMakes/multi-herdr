use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::taskledger::model::{Actor, EventKind, StepStatus, WorkerStatus};
use crate::taskledger::runs::Run;
use crate::taskledger::sql_words::word;
use crate::taskledger::store::Store;
use crate::taskledger::tasks;
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::{self, Worker};

pub const FINISH_WAIT: &str = "background";

const RECORD_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFile {
    pub pid: u32,
    pub started: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detached {
    Idle,
    Running(RunFile),
    Lost(RunFile),
}

pub fn run_path(evidence_root: &Path, task_id: &str, worker_id: &str) -> PathBuf {
    super::task_dir(evidence_root, task_id)
        .join(worker_id)
        .join("finish-run.json")
}

pub fn log_path(run: &Path) -> PathBuf {
    run.with_file_name("finish-run.log")
}

fn read(path: &Path) -> Option<RunFile> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub fn state(path: &Path) -> Detached {
    match read(path) {
        None => Detached::Idle,
        Some(r) if crate::procid::is_same(r.pid, r.started) => Detached::Running(r),
        Some(r) => Detached::Lost(r),
    }
}

pub fn record(path: &Path, pid: u32) -> Result<RunFile> {
    let started = crate::procid::start_time(pid)
        .with_context(|| format!("reading the start time of the detached finish (PID {pid})"))?;
    let run = RunFile { pid, started };
    std::fs::create_dir_all(path.parent().expect("a worker folder"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&run)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(run)
}

pub fn wait_for_record(path: &Path) -> bool {
    let me = std::process::id();
    let until = Instant::now() + RECORD_WAIT;
    while read(path).map(|r| r.pid) != Some(me) {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

pub fn clear(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostFinish {
    pub role: Option<String>,
    pub note: String,
    path: PathBuf,
    run: RunFile,
}

impl LostFinish {
    pub fn is_settled(&self) -> bool {
        state(&self.path) != Detached::Lost(self.run)
    }

    pub fn told(&self) {
        if !self.is_settled() {
            clear(&self.path);
        }
    }
}

pub fn settle_lost(store: &mut Store, evidence_root: &Path, run: &Run) -> Result<Vec<LostFinish>> {
    let mut lost = Vec::new();
    for w in workers::of_run(store.conn(), &run.run_id)? {
        let Some(task_id) = w.task_id.as_deref().filter(|_| is_live(&w)) else {
            continue;
        };
        let path = run_path(evidence_root, task_id, &w.worker_id);
        if matches!(state(&path), Detached::Lost(_)) {
            lost.extend(store.immediate(|tx| settle(tx, &w.worker_id, task_id, path))?);
        }
    }
    Ok(lost)
}

fn is_live(w: &Worker) -> bool {
    w.status().is_ok_and(WorkerStatus::is_live)
}

fn settle(
    conn: &Connection,
    worker_id: &str,
    task_id: &str,
    path: PathBuf,
) -> Result<Option<LostFinish>> {
    let w = workers::get(conn, worker_id)?;
    let Detached::Lost(run) = state(&path) else {
        return Ok(None);
    };
    if !is_live(&w) || w.task_id.as_deref() != Some(task_id) {
        return Ok(None);
    }
    let task = tasks::get(conn, task_id)?;
    let stopped = fail_running_steps(conn, &w, task_id)?;
    workers::clear_wait(conn, worker_id, FINISH_WAIT)?;
    let note = format!(
        "NOTE: The finish of {} (PID {}) is gone and left no result. Steps set to failed: {}. \
         Run horch ledger finish again.",
        task.short(),
        run.pid,
        if stopped.is_empty() {
            "none".to_string()
        } else {
            stopped.join(", ")
        }
    );
    let about = About {
        run: Some(&task.run_id),
        task: Some(task_id),
        worker: Some(worker_id),
    };
    util::event(conn, &about, Actor::Watchdog, EventKind::StepFailed, &note)?;
    Ok(Some(LostFinish {
        role: w.role,
        note,
        path,
        run,
    }))
}

fn fail_running_steps(conn: &Connection, w: &Worker, task_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "UPDATE task_steps SET status = {failed}, verdict = 'lost', ended_at = ?3,
            note = 'its horch ledger finish is gone and left no result'
         WHERE task_id = ?1 AND worker_id = ?2 AND status = {running}
           AND COALESCE(verdict, '') <> 'waiting'
         RETURNING name",
        failed = word(StepStatus::Failed),
        running = word(StepStatus::Running)
    ))?;
    let names = stmt
        .query_map([task_id, &w.worker_id, &util::now()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use super::*;
    use crate::taskledger::finish::steps_of;
    use crate::taskledger::model::StepName;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        run: Run,
        worker: String,
        task_id: String,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let made = store.immediate(|tx| {
            let run = runs::create(tx, dir.path(), &new)?;
            let task = NewTask::work("feature", "t.md", "opus");
            let task = tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            let worker = NewWorker {
                run_id: run.run_id.clone(),
                persona: "opus".into(),
                ..Default::default()
            };
            let worker = workers::insert(tx, &worker)?;
            workers::set_launch(tx, &worker, "opus-1", "claude", "opus", None)?;
            tasks::claim(tx, &worker)?;
            workers::set_wait(tx, &worker, FINISH_WAIT, "finish runs", &[], 3600)?;
            Ok((run, worker, task.task_id))
        });
        let (run, worker, task_id) = made.unwrap();
        World {
            dir,
            store,
            run,
            worker,
            task_id,
        }
    }

    impl World {
        fn step(&self, seq: i64, name: StepName, status: StepStatus, verdict: Option<&str>) {
            let row = params![
                self.task_id,
                self.worker,
                seq,
                name.as_str(),
                status.as_str(),
                verdict
            ];
            self.store
                .conn()
                .execute(
                    "INSERT INTO task_steps (task_id, worker_id, seq, name, status, verdict)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    row,
                )
                .unwrap();
        }

        fn statuses(&self) -> Vec<String> {
            let steps = steps_of(self.store.conn(), &self.task_id, &self.worker).unwrap();
            steps.into_iter().map(|s| s.status).collect()
        }

        fn run_file(&self, started_offset: u64) -> PathBuf {
            let path = run_path(self.dir.path(), &self.task_id, &self.worker);
            let me = record(&path, std::process::id()).unwrap();
            let run = RunFile {
                started: me.started + started_offset,
                ..me
            };
            std::fs::write(&path, serde_json::to_vec(&run).unwrap()).unwrap();
            path
        }

        fn settle(&mut self) -> Vec<LostFinish> {
            settle_lost(&mut self.store, self.dir.path(), &self.run).unwrap()
        }

        fn waits(&self) -> usize {
            workers::live_waits(self.store.conn(), &self.worker)
                .unwrap()
                .len()
        }
    }

    #[test]
    fn a_finish_whose_process_is_gone_fails_its_running_step() {
        let mut w = world();
        w.step(1, StepName::Check, StepStatus::Running, None);
        w.step(2, StepName::CodeSweep, StepStatus::Running, Some("waiting"));
        w.step(3, StepName::Land, StepStatus::Pending, None);
        let path = w.run_file(1);

        let lost = w.settle();

        assert_eq!(lost.len(), 1, "{lost:?}");
        assert_eq!(lost[0].role.as_deref(), Some("opus-1"));
        assert!(lost[0].note.contains("check"), "{lost:?}");
        assert!(lost[0].note.contains("horch ledger finish"), "{lost:?}");
        assert_eq!(w.statuses(), ["failed", "running", "pending"]);
        assert_eq!(w.waits(), 0, "the worker no longer waits for the finish");
        assert_eq!(
            w.settle().len(),
            1,
            "it stays lost until the worker is told"
        );
        lost[0].told();
        assert!(!path.exists());
        assert_eq!(w.settle(), []);
    }

    #[test]
    fn a_finish_that_runs_or_never_ran_is_not_lost() {
        let mut w = world();
        w.step(1, StepName::Check, StepStatus::Running, None);
        assert_eq!(w.settle(), [], "no run file");
        w.run_file(0);
        assert_eq!(w.settle(), [], "the process of the run file is alive");
        assert_eq!((w.statuses(), w.waits()), (vec!["running".to_string()], 1));
    }

    #[test]
    fn a_new_finish_keeps_its_run_file_when_the_old_one_is_told() {
        let mut w = world();
        w.run_file(1);
        let lost = w.settle();
        assert_eq!(lost.len(), 1);
        let path = w.run_file(0);
        assert!(lost[0].is_settled());
        lost[0].told();
        assert!(path.exists());
    }

    #[test]
    fn a_run_file_tells_a_live_run_from_a_lost_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = run_path(dir.path(), "task", "worker");
        assert_eq!(state(&path), Detached::Idle);
        let me = record(&path, std::process::id()).unwrap();
        assert_eq!(state(&path), Detached::Running(me));
        assert!(wait_for_record(&path), "the file names this process");
        let reused = RunFile {
            started: me.started + 1,
            ..me
        };
        std::fs::write(&path, serde_json::to_vec(&reused).unwrap()).unwrap();
        assert_eq!(state(&path), Detached::Lost(reused));
        clear(&path);
        assert_eq!(state(&path), Detached::Idle);
    }
}
