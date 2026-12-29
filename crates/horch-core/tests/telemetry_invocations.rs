use std::io::Write;
use std::path::{Path, PathBuf};

use horch_core::clock;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};
use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::telemetry::collect::{Collector, Probing};
use horch_core::telemetry::invocations::{
    self, BackfillMeta, Invocation, InvocationMode, InvocationOutcome, InvocationTail, InvokedBy,
};
use horch_core::telemetry::lock::{self, LockInfo};
use horch_core::usage::Locations;

fn at(stamp: &str) -> DateTime<Utc> {
    clock::parse(stamp).unwrap()
}

fn now() -> DateTime<Utc> {
    at("2026-12-10T12:00:00Z")
}

fn month(state: &Path, name: &str) -> PathBuf {
    horch_core::telemetry::dir(state).join(format!("invocations-{name}.jsonl"))
}

fn row(id: &str, ts: &str) -> Invocation {
    let mut r = Invocation::new("opus".into(), InvocationMode::Fresh, InvokedBy::Operator);
    r.invocation_id = id.into();
    r.ts = ts.into();
    r.outcome = InvocationOutcome::Spawned;
    r
}

fn line(r: &Invocation) -> String {
    serde_json::to_string(r).unwrap() + "\n"
}

fn append(state: &Path, id: &str, ts: &str) {
    invocations::append(state, &row(id, ts)).unwrap();
}

fn ids(tail: &InvocationTail) -> Vec<&str> {
    let mut ids: Vec<&str> = tail
        .rows()
        .iter()
        .map(|r| r.invocation_id.as_str())
        .collect();
    ids.sort_unstable();
    ids
}

fn state() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn an_append_is_seen_on_the_next_tick() {
    let dir = state();
    let mut tail = InvocationTail::default();
    assert!(!tail.tick(dir.path(), now()));
    append(dir.path(), "a", "2026-12-01T10:00:00Z");
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), ["a"]);
    append(dir.path(), "b", "2026-11-20T10:00:00Z");
    append(dir.path(), "c", "2026-12-02T10:00:00Z");
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), ["a", "b", "c"]);
}

#[test]
fn a_quiet_tick_reports_no_change() {
    let dir = state();
    append(dir.path(), "a", "2026-12-01T10:00:00Z");
    let mut tail = InvocationTail::default();
    assert!(tail.tick(dir.path(), now()));
    assert!(!tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), ["a"]);
}

#[test]
fn a_truncated_file_is_read_again_without_duplicates() {
    let dir = state();
    append(dir.path(), "a", "2026-12-01T10:00:00Z");
    append(dir.path(), "b", "2026-12-01T11:00:00Z");
    let mut tail = InvocationTail::default();
    tail.tick(dir.path(), now());
    std::fs::write(
        month(dir.path(), "2026-12"),
        line(&row("a", "2026-12-01T10:00:00Z")),
    )
    .unwrap();
    tail.tick(dir.path(), now());
    assert_eq!(ids(&tail), ["a", "b"]);
    append(dir.path(), "c", "2026-12-01T12:00:00Z");
    tail.tick(dir.path(), now());
    assert_eq!(ids(&tail), ["a", "b", "c"]);
}

#[test]
fn an_inode_change_is_read_again_without_duplicates() {
    let dir = state();
    append(dir.path(), "a", "2026-12-01T10:00:00Z");
    let mut tail = InvocationTail::default();
    tail.tick(dir.path(), now());
    let path = month(dir.path(), "2026-12");
    let other = path.with_extension("new");
    let text = line(&row("a", "2026-12-01T10:00:00Z")) + &line(&row("d", "2026-12-03T10:00:00Z"));
    std::fs::write(&other, text).unwrap();
    std::fs::rename(&other, &path).unwrap();
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), ["a", "d"]);
}

#[test]
fn a_partial_last_line_waits_for_the_next_tick() {
    let dir = state();
    append(dir.path(), "a", "2026-12-01T10:00:00Z");
    let full = line(&row("b", "2026-12-01T11:00:00Z"));
    let (head, rest) = full.split_at(full.len() / 2);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(month(dir.path(), "2026-12"))
        .unwrap();
    file.write_all(head.as_bytes()).unwrap();
    let mut tail = InvocationTail::default();
    tail.tick(dir.path(), now());
    assert_eq!(ids(&tail), ["a"]);
    file.write_all(rest.as_bytes()).unwrap();
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), ["a", "b"]);
}

#[test]
fn memory_keeps_35_days_and_an_older_query_reads_the_disk() {
    let dir = state();
    append(dir.path(), "old", "2026-10-20T10:00:00Z");
    append(dir.path(), "edge", "2026-11-04T10:00:00Z");
    append(dir.path(), "new", "2026-12-01T10:00:00Z");
    let mut tail = InvocationTail::default();
    tail.tick(dir.path(), now());
    assert_eq!(ids(&tail), ["new"]);
    let read = invocations::read_between(dir.path(), at("2026-10-01T00:00:00Z"), now());
    let mut got: Vec<&str> = read.iter().map(|r| r.invocation_id.as_str()).collect();
    got.sort_unstable();
    assert_eq!(got, ["edge", "new", "old"]);
    let read = invocations::read_between(
        dir.path(),
        at("2026-11-01T00:00:00Z"),
        at("2026-11-30T00:00:00Z"),
    );
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].invocation_id, "edge");
}

#[test]
fn an_aged_row_leaves_memory() {
    let dir = state();
    append(dir.path(), "a", "2026-11-10T10:00:00Z");
    let mut tail = InvocationTail::default();
    tail.tick(dir.path(), now());
    assert_eq!(ids(&tail), ["a"]);
    assert!(tail.tick(dir.path(), at("2026-12-20T00:00:00Z")));
    assert!(tail.rows().is_empty());
}

#[test]
fn pruning_deletes_only_months_whose_last_day_is_older_than_400_days() {
    let dir = state();
    for name in ["2026-08", "2026-09", "2026-10", "2026-11"] {
        let ts = format!("{name}-15T10:00:00Z");
        append(dir.path(), name, &ts);
    }
    let cutoff_is_october_31 = at("2027-12-05T12:00:00Z");
    assert_eq!(
        invocations::prune(dir.path(), cutoff_is_october_31).unwrap(),
        2
    );
    for (name, kept) in [
        ("2026-08", false),
        ("2026-09", false),
        ("2026-10", true),
        ("2026-11", true),
    ] {
        assert_eq!(month(dir.path(), name).is_file(), kept, "{name}");
    }
}

fn record(id: &str, created_at: &str, via: Option<&str>) -> Record {
    Record {
        record_id: id.into(),
        agent: "claude".into(),
        tier: "opus".into(),
        model: "claude-opus-5-5".into(),
        role: format!("opus-{id}"),
        created_at: created_at.into(),
        via: via.map(Into::into),
        ..Record::default()
    }
}

fn backfill(state: &Path, records: &[Record]) -> Option<BackfillMeta> {
    invocations::backfill(state, records, now(), 35).unwrap()
}

fn all_rows(state: &Path) -> Vec<Invocation> {
    invocations::read_between(state, at("2000-01-01T00:00:00Z"), now())
}

#[test]
fn backfill_runs_one_time() {
    let dir = state();
    let records = [
        record("r1", "2026-12-01T10:00:00Z", None),
        record("r2", "2026-11-20T10:00:00Z", Some("sonnet")),
        record("r-old", "2026-10-01T10:00:00Z", None),
    ];
    let meta = backfill(dir.path(), &records).unwrap();
    assert_eq!(meta.rows, 2);
    assert_eq!(backfill(dir.path(), &records), None);
    let rows = all_rows(dir.path());
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.backfilled));
    let r2 = rows
        .iter()
        .find(|r| r.record_id.as_deref() == Some("r2"))
        .unwrap();
    assert_eq!(r2.invocation_id, "backfill-r2");
    assert_eq!(r2.outcome, InvocationOutcome::Substituted);
    assert_eq!(r2.ran_as.as_deref(), Some("sonnet"));
    assert_eq!(r2.by, InvokedBy::Orchestrator);
    assert_eq!(r2.pool.as_deref(), Some("claude"));
}

#[test]
fn backfill_skips_recorded_ids_and_a_repeat_after_a_crash_adds_no_duplicate() {
    let dir = state();
    let mut live = row("live", "2026-12-05T10:00:00Z");
    live.record_id = Some("r1".into());
    invocations::append(dir.path(), &live).unwrap();
    let records = [
        record("r1", "2026-12-01T10:00:00Z", None),
        record("r2", "2026-12-02T10:00:00Z", None),
    ];
    let mut crashed = row("backfill-r2", "2026-12-02T10:00:00Z");
    crashed.record_id = Some("r2".into());
    crashed.backfilled = true;
    invocations::append(dir.path(), &crashed).unwrap();
    let meta = backfill(dir.path(), &records).unwrap();
    assert_eq!(meta.rows, 0);
    assert_eq!(all_rows(dir.path()).len(), 2);
}

#[test]
fn complete_since_is_the_earliest_live_row() {
    let dir = state();
    append(dir.path(), "late", "2026-12-05T10:00:00Z");
    append(dir.path(), "early", "2026-11-25T10:00:00Z");
    let meta = backfill(dir.path(), &[record("r1", "2026-11-20T10:00:00Z", None)]).unwrap();
    assert_eq!(meta.complete_since, "2026-11-25T10:00:00Z");
    assert_eq!(meta.completed_at, clock::stamp(now()));
    assert_eq!(invocations::read_backfill(dir.path()), Some(meta));
}

#[test]
fn complete_since_is_the_completion_time_without_live_rows() {
    let dir = state();
    let meta = backfill(dir.path(), &[record("r1", "2026-11-20T10:00:00Z", None)]).unwrap();
    assert_eq!(meta.complete_since, meta.completed_at);
    assert_eq!(meta.schema, 1);
    assert_eq!(meta.rows, 1);
}

fn locations(root: &Path) -> Locations {
    let home = root.join("home");
    Locations {
        home: home.clone(),
        claude_projects: home.join(".claude/projects"),
        codex_sessions: home.join(".codex/sessions"),
        pi_sessions: home.join(".pi/agent/sessions"),
        opencode_db: home.join(".local/share/opencode/opencode.db"),
        sqlite3: PathBuf::from("sqlite3"),
    }
}

fn state_with_a_record(root: &Path) -> PathBuf {
    let state = root.join("state");
    ExecutionStore::for_project(&state, "/repo")
        .start(Record {
            record_id: "r-1".into(),
            agent: "claude".into(),
            tier: "opus".into(),
            model: "opus".into(),
            role: "opus-1".into(),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
    state
}

fn this_process() -> LockInfo {
    let pid = std::process::id();
    LockInfo {
        pid,
        pid_start: horch_core::procid::start_time(pid),
        ..LockInfo::default()
    }
}

#[test]
fn only_the_lock_holder_backfills_and_the_collector_shows_the_rows() {
    let tmp = state();
    let state = state_with_a_record(tmp.path());
    let now = clock::now();
    let mut viewer =
        Collector::open_at(&state, locations(tmp.path()), Probing::Never, now).unwrap();
    viewer.tick(now).unwrap();
    assert!(viewer.invocations().is_empty());
    assert_eq!(
        viewer.shared().read().unwrap().invocations_complete_since,
        None
    );

    let held = lock::acquire(&state, &this_process()).unwrap().unwrap();
    let mut c = Collector::open_at(&state, locations(tmp.path()), Probing::Never, now).unwrap();
    c.tick(now).unwrap();
    held.release();
    let got: Vec<&str> = c
        .invocations()
        .iter()
        .map(|r| r.invocation_id.as_str())
        .collect();
    assert_eq!(got, ["backfill-r-1"]);
    assert_eq!(
        c.shared().read().unwrap().invocations_complete_since,
        Some(clock::stamp(now))
    );
    let old = invocations::read_between(&state, now - TimeDelta::days(90), now);
    assert_eq!(old.len(), 1);
}
