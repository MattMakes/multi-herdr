use super::*;
use crate::execution::store::STATE_DB;

const KEY: StartupKey<'static> = StartupKey::Record("e1");

#[test]
fn a_startup_error_is_read_once_then_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let since = std::time::SystemTime::now() - Duration::from_secs(1);
    write_startup_error(tmp.path(), KEY, "no brief\n").unwrap();
    let path = startup_error_path(tmp.path(), KEY).unwrap();
    assert!(path.is_file());
    assert_eq!(
        take_startup_error(tmp.path(), KEY, since).as_deref(),
        Some("no brief")
    );
    assert!(!path.exists(), "the file is deleted after it is read");
    assert_eq!(take_startup_error(tmp.path(), KEY, since), None);
}

#[test]
fn a_stale_startup_error_is_deleted_and_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    write_startup_error(tmp.path(), KEY, "old").unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    assert_eq!(take_startup_error(tmp.path(), KEY, later), None);
    assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
}

fn write_startup_error_at(dir: &Path, at: SystemTime) {
    write_startup_error(dir, KEY, "boom").unwrap();
    let path = startup_error_path(dir, KEY).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

#[test]
fn a_startup_error_in_the_spawns_second_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    write_startup_error_at(tmp.path(), second);
    let since = second + Duration::from_millis(900);
    assert_eq!(
        take_startup_error(tmp.path(), KEY, since).as_deref(),
        Some("boom")
    );
}

#[test]
fn a_startup_error_from_the_second_before_is_stale() {
    let tmp = tempfile::tempdir().unwrap();
    let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    write_startup_error_at(tmp.path(), second - Duration::from_millis(1));
    let since = second + Duration::from_millis(900);
    assert_eq!(take_startup_error(tmp.path(), KEY, since), None);
    assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
}

#[test]
fn a_key_that_is_a_path_writes_no_startup_error() {
    let tmp = tempfile::tempdir().unwrap();
    for key in [
        StartupKey::Record("../x"),
        StartupKey::Record(""),
        StartupKey::Pane("w1:../x"),
        StartupKey::Pane(""),
    ] {
        assert!(startup_error_path(tmp.path(), key).is_none(), "{key:?}");
        assert!(write_startup_error(tmp.path(), key, "e").is_err());
    }
    assert!(!tmp.path().join("x.txt").exists());
}

#[test]
fn a_startup_key_names_its_file_by_its_kind() {
    for (key, want) in [
        (StartupKey::Record("e1"), Some("record-e1.txt")),
        (StartupKey::Record("Rec_a-9"), Some("record-Rec_a-9.txt")),
        (StartupKey::Pane("w1:p2"), Some("pane-w1_p2.txt")),
        (StartupKey::Pane("w-1:p_2"), Some("pane-w-1_p_2.txt")),
        (StartupKey::Pane("a:b:c"), Some("pane-a_b_c.txt")),
        (StartupKey::Pane(":"), Some("pane-_.txt")),
        (StartupKey::Record(""), None),
        (StartupKey::Record("w1:p2"), None),
        (StartupKey::Record("a.b"), None),
        (StartupKey::Record("a b"), None),
        (StartupKey::Record("é"), None),
        (StartupKey::Record("a/b"), None),
        (StartupKey::Record("a\\b"), None),
        (StartupKey::Pane(""), None),
        (StartupKey::Pane("w1:p2.json"), None),
        (StartupKey::Pane("w1:p 2"), None),
        (StartupKey::Pane("w1:é"), None),
        (StartupKey::Pane("w1/2:p"), None),
    ] {
        assert_eq!(key.file_name().as_deref(), want, "{key:?}");
    }
}

#[test]
fn an_error_reaches_only_the_wait_of_its_record() {
    let tmp = tempfile::tempdir().unwrap();
    let since = std::time::SystemTime::now() - Duration::from_secs(1);
    let poll = Duration::from_millis(5);
    let short = Duration::from_millis(30);
    let a = [StartupKey::Record("rec-a"), StartupKey::Pane("wA:p2")];
    let b = [StartupKey::Record("rec-b"), StartupKey::Pane("wB:p2")];
    write_startup_error(tmp.path(), StartupKey::Record("rec-b"), "B failed").unwrap();
    assert_eq!(
        await_worker(tmp.path(), &a, since, short, poll, &mut || false),
        WorkerStart::Waiting,
        "A does not take B's error"
    );
    assert_eq!(
        await_worker(tmp.path(), &b, since, short, poll, &mut || false),
        WorkerStart::Failed("B failed".into())
    );

    let no_brief = StartupKey::Pane("wA:p2");
    write_startup_error(tmp.path(), no_brief, "A has no brief").unwrap();
    assert_eq!(
        await_worker(tmp.path(), &b, since, short, poll, &mut || false),
        WorkerStart::Waiting
    );
    assert_eq!(
        await_worker(tmp.path(), &a, since, short, poll, &mut || false),
        WorkerStart::Failed("A has no brief".into())
    );
}

#[test]
fn await_worker_returns_the_first_of_error_registration_and_timeout() {
    let tmp = tempfile::tempdir().unwrap();
    let since = std::time::SystemTime::now() - Duration::from_secs(1);
    let poll = Duration::from_millis(5);
    let long = Duration::from_secs(30);
    assert_eq!(
        await_worker(tmp.path(), &[KEY], since, long, poll, &mut || true),
        WorkerStart::Registered
    );
    assert_eq!(
        await_worker(
            tmp.path(),
            &[KEY],
            since,
            Duration::from_millis(30),
            poll,
            &mut || false
        ),
        WorkerStart::Waiting
    );
    let mut polls = 0;
    let start = await_worker(tmp.path(), &[KEY], since, long, poll, &mut || {
        polls += 1;
        if polls == 3 {
            write_startup_error(tmp.path(), KEY, "boom").unwrap();
        }
        false
    });
    assert_eq!(start, WorkerStart::Failed("boom".into()));
    assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
}

#[test]
fn horch_sessions_shows_the_startup_error() {
    let tmp = tempfile::tempdir().unwrap();
    let ledger = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/p");
    ledger
        .start(crate::execution::legacy::Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
    let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/p");
    store
        .append("r1", EVENT_STARTUP_FAILED, "project dir '/p' is missing")
        .unwrap();
    let r = store.get("r1").unwrap();
    let h = r.history.last().unwrap();
    assert_eq!(h.event, EVENT_STARTUP_FAILED);
    assert_eq!(h.text, "project dir '/p' is missing");
    let out = ExecutionStore::render_text(&ledger.read().unwrap());
    assert!(
        out.contains("  startup-failed @ ") && out.contains(": project dir '/p' is missing\n"),
        "{out}"
    );
}
