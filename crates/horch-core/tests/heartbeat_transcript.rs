use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use horch_core::taskledger::orchestrator_heartbeat::transcript_written_at;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::workers::{self, NewWorker, Worker};
use horch_core::taskledger::Store;

const WRITTEN: u64 = 1_790_000_000;

fn worker_with_transcript(dir: &Path, transcript: Option<&Path>) -> Worker {
    let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
    let new = NewRun {
        slug: "beat".into(),
        ..Default::default()
    };
    let run = store.immediate(|tx| runs::create(tx, dir, &new)).unwrap();
    let new = NewWorker {
        run_id: run.run_id,
        persona: "opus".into(),
        ..Default::default()
    };
    let id = workers::insert(store.conn(), &new).unwrap();
    let path = transcript.map(|p| p.to_string_lossy().into_owned());
    workers::set_session(store.conn(), &id, Some("s"), path.as_deref()).unwrap();
    workers::get(store.conn(), &id).unwrap()
}

#[test]
fn the_transcript_time_is_the_modification_time_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let transcript = dir.path().join("t.jsonl");
    let file = std::fs::File::create(&transcript).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(WRITTEN))
        .unwrap();
    let worker = worker_with_transcript(dir.path(), Some(&transcript));
    assert_eq!(
        transcript_written_at(&worker).as_deref(),
        Some("2026-09-21T14:13:20Z")
    );
}

#[test]
fn a_worker_without_a_readable_transcript_has_no_transcript_time() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone.jsonl");
    let worker = worker_with_transcript(dir.path(), Some(&gone));
    assert_eq!(transcript_written_at(&worker), None);
    let other = tempfile::tempdir().unwrap();
    let worker = worker_with_transcript(other.path(), None);
    assert_eq!(transcript_written_at(&worker), None);
}
