use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Barrier;
use std::time::{Duration, Instant};

use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::taskledger::model::{Actor, EventKind, ProgressSource};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask};
use horch_core::taskledger::watchdog::{self, Observation, Observer};
use horch_core::taskledger::workers::{self, NewWorker, Worker};
use horch_core::taskledger::Store;

const WRITERS: usize = 30;
const WATCHDOGS: usize = 9;
const ROUNDS: usize = 3;
const OLD_RECORDS: usize = 1_000;
const RECORD_BYTES: usize = 2_000;

struct Alive;

impl Observer for Alive {
    fn observe(&self, _: &Worker) -> Observation {
        Observation {
            agent_alive: true,
            ..Default::default()
        }
    }
}

struct Fleet {
    dir: tempfile::TempDir,
    run: Run,
    workers: Vec<String>,
}

impl Fleet {
    fn db(&self) -> PathBuf {
        self.dir.path().join("ledger.sqlite3")
    }

    fn sessions(&self) -> ExecutionStore {
        ExecutionStore::in_db(self.dir.path(), &self.db(), "/repo")
    }
}

fn session(id: &str, task: String) -> Record {
    Record {
        record_id: id.into(),
        role: id.into(),
        task,
        ..Default::default()
    }
}

fn fleet() -> Fleet {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let (run, workers) = store
        .immediate(|tx| {
            let new = NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run = runs::create(tx, Path::new("/repo"), &new)?;
            let mut ids = Vec::new();
            for i in 0..WRITERS {
                let task = NewTask::work(&format!("t{i}"), &format!("t{i}.md"), "opus");
                tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let new = NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "opus".into(),
                    role: Some(format!("opus-{i}")),
                    ..Default::default()
                };
                let id = workers::insert(tx, &new)?;
                workers::supervisor_started(tx, &id, 1, Some(1))?;
                workers::agent_started(tx, &id, 2, Some(2))?;
                ids.push(id);
            }
            Ok((run, ids))
        })
        .unwrap();
    let fleet = Fleet { dir, run, workers };
    fleet
        .sessions()
        .update(|records| {
            let old =
                (0..OLD_RECORDS).map(|i| session(&format!("old-{i}"), "x".repeat(RECORD_BYTES)));
            records.extend(old);
            Ok(())
        })
        .unwrap();
    fleet
}

fn timed(longest: &mut Duration, call: impl FnOnce()) {
    let start = Instant::now();
    call();
    *longest = (*longest).max(start.elapsed());
}

fn note(round: usize) -> String {
    format!("round {round}")
}

fn write_as_worker(fleet: &Fleet, worker: &str) -> Duration {
    let sessions = fleet.sessions();
    let open = || Store::open(&fleet.db()).unwrap();
    let mut longest = Duration::ZERO;
    timed(&mut longest, || {
        sessions.start(session(worker, "spawn".into())).unwrap()
    });
    timed(&mut longest, || {
        let claim = open().immediate(|tx| tasks::claim(tx, worker)).unwrap();
        assert!(matches!(claim, ClaimOutcome::Claimed(_)));
    });
    for round in 0..ROUNDS {
        timed(&mut longest, || {
            workers::checkin(open().conn(), worker).unwrap()
        });
        timed(&mut longest, || {
            let (source, kind) = (ProgressSource::Agent, EventKind::Progress);
            open()
                .immediate(|tx| workers::progress(tx, worker, source, kind, &note(round)))
                .unwrap()
        });
        timed(&mut longest, || {
            sessions.append(worker, "note", &note(round)).unwrap()
        });
    }
    longest
}

fn watch_until(fleet: &Fleet, done: &AtomicBool) {
    let mut store = Store::open(&fleet.db()).unwrap();
    while !done.load(Ordering::SeqCst) {
        watchdog::check_run(&mut store, &fleet.run, &Alive, false).unwrap();
        fleet.sessions().read().unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn run_together(fleet: &Fleet) -> Duration {
    let start = Barrier::new(WRITERS + WATCHDOGS);
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..WATCHDOGS {
            s.spawn(|| {
                start.wait();
                watch_until(fleet, &done);
            });
        }
        let writers: Vec<_> = fleet
            .workers
            .iter()
            .map(|worker| {
                let start = &start;
                s.spawn(move || {
                    start.wait();
                    write_as_worker(fleet, worker)
                })
            })
            .collect();
        let waits: Vec<_> = writers.into_iter().map(|w| w.join()).collect();
        done.store(true, Ordering::SeqCst);
        waits.into_iter().map(|w| w.unwrap()).max().unwrap()
    })
}

fn assert_every_write_is_stored(fleet: &Fleet) {
    let store = Store::open(&fleet.db()).unwrap();
    let records = fleet.sessions().read().unwrap();
    assert_eq!(records.len(), OLD_RECORDS + WRITERS);
    for worker in &fleet.workers {
        let row = workers::get(store.conn(), worker).unwrap();
        assert!(row.task_id.is_some() && row.last_checkin_at.is_some());
        let record = records.iter().find(|r| r.record_id == *worker).unwrap();
        let notes = record.history.iter().filter(|h| h.event == "note");
        let notes: Vec<&str> = notes.map(|h| h.text.as_str()).collect();
        assert_eq!(notes, (0..ROUNDS).map(note).collect::<Vec<_>>());
        let progress: usize = store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE worker_id = ?1 AND kind = ?2 AND text LIKE 'round %'",
                [worker.as_str(), EventKind::Progress.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(progress, ROUNDS);
    }
}

#[test]
fn taskledger_30_writers_and_9_watchdogs_lose_no_write() {
    let fleet = fleet();
    let longest = run_together(&fleet);
    let log = std::fs::metadata(fleet.dir.path().join("ledger.sqlite3-wal"));
    println!(
        "longest call {longest:?}, log {} bytes",
        log.map_or(0, |log| log.len())
    );
    assert_every_write_is_stored(&fleet);
}
