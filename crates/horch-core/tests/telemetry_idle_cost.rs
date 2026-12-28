use crate::common;

use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use common::*;
use horch_core::clock;
use horch_core::execution::legacy::Record;
use horch_core::execution::store::{read_all_projects, ExecutionStore, SessionCache};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;
use horch_core::telemetry::collect::{Collector, Probing, SEARCH_AGAIN_S};
use horch_core::telemetry::store::read_all;

const SESSIONS: usize = 40;

fn now() -> DateTime<Utc> {
    clock::parse("2026-09-28T18:00:00Z").unwrap()
}

fn at(seconds: i64) -> DateTime<Utc> {
    now() + Duration::seconds(seconds)
}

fn session(id: &str) -> Record {
    Record {
        record_id: id.into(),
        session_id: Some(id.into()),
        agent: "claude".into(),
        role: id.into(),
        status: "done".into(),
        project: Some("/repo".into()),
        created_at: "2026-09-28T12:00:00Z".into(),
        updated_at: "2026-09-28T12:00:00Z".into(),
        ..Record::default()
    }
}

struct Ledger {
    dir: tempfile::TempDir,
    cache: SessionCache,
    seconds: i64,
}

impl Ledger {
    fn with_sessions(count: usize) -> Ledger {
        let ledger = Ledger {
            dir: tempfile::tempdir().unwrap(),
            cache: SessionCache::default(),
            seconds: 0,
        };
        ledger.write(|records| records.extend((0..count).map(|i| session(&format!("s{i}")))));
        ledger
    }

    fn db(&self) -> PathBuf {
        self.dir.path().join("ledger.sqlite3")
    }

    fn write(&self, change: impl FnOnce(&mut Vec<Record>)) {
        write_sessions(self.dir.path(), change);
    }

    fn refresh(&mut self) -> (bool, u64, u64) {
        let work = self.refresh_after(2);
        self.assert_same_as_a_full_read();
        work
    }

    fn refresh_before_the_next_full_read(&mut self) -> (bool, u64, u64) {
        let work = self.refresh_after(1);
        self.assert_same_as_a_full_read();
        work
    }

    fn refresh_after(&mut self, seconds: i64) -> (bool, u64, u64) {
        let (rows, parsed) = (self.cache.rows_read, self.cache.records_parsed);
        self.seconds += seconds;
        let db = self.db();
        let changed = self.cache.refresh(&db, Some(&db), at(self.seconds));
        let cache = &self.cache;
        (
            changed,
            cache.rows_read - rows,
            cache.records_parsed - parsed,
        )
    }

    fn assert_same_as_a_full_read(&self) {
        let (root, db) = (self.dir.path(), self.db());
        let cached = self.cache.merge(root, Vec::new());
        let full = read_all_projects(root, &db, Some(&db));
        assert_eq!(cached.len(), full.len());
        for (cached, full) in cached.iter().zip(&full) {
            assert_eq!(cached.project, full.project);
            assert_eq!(cached.records, full.records);
        }
    }

    fn records(&self) -> Vec<Record> {
        let projects = self.cache.merge(self.dir.path(), Vec::new());
        projects.into_iter().flat_map(|p| p.records).collect()
    }
}

fn write_sessions(state: &Path, change: impl FnOnce(&mut Vec<Record>)) {
    ExecutionStore::for_project(state, "/repo")
        .update(|records| {
            change(records);
            Ok(())
        })
        .unwrap();
}

#[test]
fn an_unchanged_ledger_is_not_read_again() {
    let mut ledger = Ledger::with_sessions(SESSIONS);
    let all = SESSIONS as u64;
    assert_eq!(ledger.refresh(), (true, all, all));
    assert_eq!(ledger.refresh(), (false, 0, 0));
}

#[test]
fn a_changed_and_a_new_record_are_the_only_ones_parsed() {
    let mut ledger = Ledger::with_sessions(SESSIONS);
    ledger.refresh();
    ledger.write(|records| records[3].task = "changed".into());
    assert_eq!(ledger.refresh(), (true, SESSIONS as u64, 1));
    assert_eq!(ledger.records()[3].task, "changed");

    ledger.write(|records| records.push(session("new")));
    assert_eq!(ledger.refresh(), (true, SESSIONS as u64 + 1, 1));
    assert!(ledger.records().iter().any(|r| r.record_id == "new"));
}

#[test]
fn a_removed_record_disappears() {
    let mut ledger = Ledger::with_sessions(SESSIONS);
    ledger.refresh();
    let store = Store::open(&ledger.db()).unwrap();
    let delete = "DELETE FROM session_records WHERE record_id = 's3'";
    assert_eq!(store.conn().execute(delete, []).unwrap(), 1);
    assert_eq!(ledger.refresh(), (true, SESSIONS as u64 - 1, 0));
    assert!(ledger.records().iter().all(|r| r.record_id != "s3"));
}

#[test]
fn a_write_by_another_process_is_seen() {
    if !need_sqlite("a_write_by_another_process_is_seen") {
        return;
    }
    let mut ledger = Ledger::with_sessions(SESSIONS);
    ledger.refresh();
    let sql = "UPDATE session_records SET record_json =
               json_set(record_json, '$.task', 'from outside') WHERE record_id = 's5'";
    let status = std::process::Command::new(sqlite3().unwrap())
        .args([ledger.db().as_os_str(), sql.as_ref()])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(ledger.refresh(), (true, SESSIONS as u64, 1));
    assert_eq!(ledger.records()[5].task, "from outside");
}

#[test]
fn a_replaced_and_a_deleted_ledger_file_are_seen() {
    let mut ledger = Ledger::with_sessions(SESSIONS);
    ledger.refresh();
    let other = Ledger::with_sessions(2);
    let checkpoint = "PRAGMA wal_checkpoint(TRUNCATE)";
    let store = Store::open(&other.db()).unwrap();
    store.conn().query_row(checkpoint, [], |_| Ok(())).unwrap();
    drop(store);
    remove_ledger(&ledger.db());
    std::fs::copy(other.db(), ledger.db()).unwrap();
    ledger.refresh();
    assert_eq!(ledger.records().len(), 2);

    remove_ledger(&ledger.db());
    assert!(ledger.refresh_after(2).0);
    assert_eq!(ledger.records(), []);
    assert!(!ledger.refresh_after(2).0);
}

const COLD_SESSIONS: usize = 5000;
const WARM_SESSIONS: usize = 3;

fn busy_ledger() -> Ledger {
    let mut ledger = Ledger::with_sessions(COLD_SESSIONS);
    ledger.write(|records| {
        for old in records.iter_mut() {
            old.updated_at = "2026-09-20T12:00:00Z".into();
        }
        records.extend((0..WARM_SESSIONS).map(|i| session(&format!("warm{i}"))));
    });
    let all = (COLD_SESSIONS + WARM_SESSIONS) as u64;
    assert_eq!(ledger.refresh(), (true, all, all));
    ledger
}

fn delete_session(ledger: &Ledger, id: &str) {
    let store = Store::open(&ledger.db()).unwrap();
    let delete = "DELETE FROM session_records WHERE record_id = ?1";
    assert_eq!(store.conn().execute(delete, [id]).unwrap(), 1);
}

#[test]
fn a_write_to_a_large_ledger_reads_only_the_sessions_that_can_change() {
    let mut ledger = busy_ledger();
    let warm = WARM_SESSIONS as u64;
    ledger.write(|records| records[COLD_SESSIONS].task = "changed".into());
    assert_eq!(ledger.refresh_before_the_next_full_read(), (true, warm, 1));

    ledger.write(|records| records.push(session("new")));
    assert_eq!(
        ledger.refresh_before_the_next_full_read(),
        (true, warm + 1, 1)
    );

    delete_session(&ledger, "warm1");
    assert_eq!(ledger.refresh_before_the_next_full_read(), (true, warm, 0));
}

#[test]
fn a_deleted_old_session_of_a_large_ledger_disappears_at_the_next_read() {
    let mut ledger = busy_ledger();
    delete_session(&ledger, "s7");
    assert!(ledger.refresh().0);
    assert!(ledger.records().iter().all(|r| r.record_id != "s7"));
}

#[test]
fn a_live_session_of_a_large_ledger_shows_at_the_next_read_when_it_is_old() {
    let mut ledger = busy_ledger();
    ledger.write(|records| {
        records[7].status = "working".into();
        records[7].state = None;
    });
    ledger.refresh_after(30);
    ledger.write(|records| records[7].task = "changed".into());
    assert_eq!(ledger.refresh(), (true, WARM_SESSIONS as u64 + 1, 1));
    assert_eq!(ledger.records()[7].task, "changed");
}

#[test]
fn a_changed_old_session_of_a_large_ledger_shows_without_a_second_write() {
    let mut ledger = busy_ledger();
    ledger.write(|records| records[7].task = "changed".into());
    assert_eq!(ledger.refresh_after(2), (false, WARM_SESSIONS as u64, 0));

    let all = (COLD_SESSIONS + WARM_SESSIONS) as u64;
    assert_eq!(ledger.refresh_after(30), (true, all, 1));
    assert_eq!(ledger.records()[7].task, "changed");
    assert_eq!(ledger.refresh_after(30), (false, 0, 0));
}

fn add_worker(ledger: &Ledger) -> String {
    let add = |tx: &rusqlite::Transaction| {
        let run = NewRun {
            slug: "r1".into(),
            ..NewRun::default()
        };
        let worker = NewWorker {
            run_id: runs::create(tx, Path::new("/repo"), &run)?.run_id,
            persona: "opus".into(),
            role: Some("opus-domain-1".into()),
            ..NewWorker::default()
        };
        workers::insert(tx, &worker)
    };
    Store::open(&ledger.db()).unwrap().immediate(add).unwrap()
}

fn touch_worker(ledger: &Ledger, worker: &str, column: &str) {
    let sql = format!("UPDATE workers SET {column} = '2030-01-01T00:00:00Z' WHERE worker_id = ?1");
    let store = Store::open(&ledger.db()).unwrap();
    assert_eq!(store.conn().execute(&sql, [worker]).unwrap(), 1);
}

#[test]
fn a_check_in_of_a_worker_changes_no_record_and_its_progress_does() {
    let mut ledger = Ledger::with_sessions(1);
    let worker = add_worker(&ledger);
    ledger.refresh();
    touch_worker(&ledger, &worker, "last_checkin_at");
    assert!(!ledger.refresh().0);
    touch_worker(&ledger, &worker, "last_progress_at");
    assert!(ledger.refresh().0);
}

fn remove_ledger(db: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
}

#[test]
fn a_new_worker_of_the_task_ledger_is_seen() {
    let mut ledger = Ledger::with_sessions(1);
    ledger.refresh();
    add_worker(&ledger);
    assert!(ledger.refresh().0);
    let records = ledger.records();
    assert!(records.iter().any(|r| r.role == "opus-domain-1"));
}

struct Idle {
    world: World,
    collector: Collector,
}

#[derive(Debug, PartialEq, Clone, Copy)]
struct Work {
    rows: u64,
    parsed: u64,
    checked: u64,
    searched: u64,
    transcripts: u64,
    snapshots: u64,
}

const NOTHING: Work = Work {
    rows: 0,
    parsed: 0,
    checked: 0,
    searched: 0,
    transcripts: 0,
    snapshots: 0,
};

impl Idle {
    fn start() -> Idle {
        let world = empty_world();
        for i in 0..SESSIONS / 2 {
            write_transcript(&world, &format!("s{i}"));
        }
        write_sessions(&world.state, |records| {
            records.extend((0..SESSIONS).map(|i| session(&format!("s{i}"))));
        });
        let collector =
            Collector::open_at(&world.state, world.loc.clone(), Probing::Never, now()).unwrap();
        let mut idle = Idle { world, collector };
        let first = idle.tick(0);
        assert_eq!(first.checked, SESSIONS as u64);
        assert_eq!(first.transcripts, SESSIONS as u64 / 2);
        idle
    }

    fn total(&self) -> Work {
        let c = &self.collector;
        Work {
            rows: c.sessions.rows_read,
            parsed: c.sessions.records_parsed,
            checked: c.records_checked,
            searched: c.searches,
            transcripts: c.transcripts_read,
            snapshots: c.snapshots_built,
        }
    }

    fn tick(&mut self, seconds: i64) -> Work {
        let before = self.total();
        self.collector.tick(at(seconds)).unwrap();
        let after = self.total();
        Work {
            rows: after.rows - before.rows,
            parsed: after.parsed - before.parsed,
            checked: after.checked - before.checked,
            searched: after.searched - before.searched,
            transcripts: after.transcripts - before.transcripts,
            snapshots: after.snapshots - before.snapshots,
        }
    }

    fn event_count(&self, record: &str) -> usize {
        let events = read_all(&horch_core::telemetry::dir(&self.world.state));
        events.iter().filter(|e| e.record_id == record).count()
    }
}

fn empty_world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let (home, state) = (tmp.path().join("home"), tmp.path().join("state"));
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(home.join(".claude/projects/-repo")).unwrap();
    World {
        loc: locations(&home),
        _tmp: tmp,
        home,
        state,
    }
}

fn transcript(world: &World, id: &str) -> PathBuf {
    let folder = world.loc.claude_projects.join("-repo");
    folder.join(format!("{id}.jsonl"))
}

fn message(id: &str) -> String {
    let line = serde_json::json!({
        "type": "assistant", "timestamp": "2026-09-28T12:00:00Z",
        "message": {
            "id": id, "role": "assistant", "model": "claude-sonnet-5", "content": [],
            "usage": {"input_tokens": 2, "output_tokens": 3},
        },
    });
    format!("{line}\n")
}

fn write_transcript(world: &World, id: &str) {
    let path = transcript(world, id);
    std::fs::write(&path, message(&format!("m-{id}"))).unwrap();
    make_old(&path);
}

fn append_message(world: &World, id: &str) {
    let path = transcript(world, id);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text + &message(&format!("m2-{id}"))).unwrap();
    make_old(&path);
}

fn make_old(path: &Path) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified((now() - Duration::hours(6)).into())
        .unwrap();
}

#[test]
fn an_idle_tick_does_no_work() {
    let mut idle = Idle::start();
    for seconds in [2, 4, 6] {
        assert_eq!(idle.tick(seconds), NOTHING, "at +{seconds} s");
    }
}

#[test]
fn a_settled_session_is_checked_again_after_the_search_period() {
    let mut idle = Idle::start();
    append_message(&idle.world, "s0");
    assert_eq!(idle.tick(2), NOTHING);
    let checked = idle.tick(SEARCH_AGAIN_S);
    assert_eq!((checked.rows, checked.parsed), (0, 0));
    assert_eq!(checked.checked, SESSIONS as u64);
    assert_eq!(checked.searched, SESSIONS as u64 / 2);
    assert_eq!(checked.transcripts, 1, "only the transcript that grew");
    assert_eq!(idle.event_count("s0"), 2);
}

#[test]
fn a_changed_record_is_checked_at_the_next_tick() {
    let mut idle = Idle::start();
    append_message(&idle.world, "s0");
    write_transcript(&idle.world, "s30");
    write_sessions(&idle.world.state, |records| {
        for i in [0, 30] {
            records[i].updated_at = clock::stamp(now());
        }
    });
    let work = idle.tick(2);
    assert_eq!((work.parsed, work.checked, work.transcripts), (2, 2, 2));
    assert_eq!((idle.event_count("s0"), idle.event_count("s30")), (2, 1));
}

#[test]
fn a_live_session_is_checked_at_every_tick() {
    let mut idle = Idle::start();
    write_sessions(&idle.world.state, |records| {
        records[0].status = "working".into();
        records[0].state = None;
    });
    idle.tick(2);
    append_message(&idle.world, "s0");
    let work = idle.tick(4);
    assert_eq!((work.checked, work.transcripts), (1, 1));
    assert_eq!(idle.event_count("s0"), 2);
}
