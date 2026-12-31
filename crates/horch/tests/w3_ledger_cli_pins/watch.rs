use std::fs::{File, FileTimes};
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{json, World};

fn world_with_a_claimed_task() -> (World, String) {
    claimed_task_in(World::new())
}

fn claimed_task_in(w: World) -> (World, String) {
    w.ok(&["ledger", "run", "new", "r1", "--check-every", "3600"]);
    w.ok(&["ledger", "add", "--file", "t1.md", "--primary", "dev"]);
    let id = w
        .ok(&[
            "ledger",
            "worker",
            "new",
            "--persona",
            "dev",
            "--role",
            "dev1",
        ])
        .trim()
        .to_string();
    assert_eq!(w.run_as(Some(&id), &["ledger", "claim"]).code, 0);
    (w, id)
}

#[test]
fn watch_once_reports_in_text_and_json() {
    let (w, _) = claimed_task_in(World::at("2026-12-01T10:00:00Z"));
    assert_eq!(
        w.ok(&["ledger", "watch", "--once"]),
        "No worker was due for a check.\n"
    );
    assert_eq!(w.ok(&["ledger", "watch", "--once", "--json"]), "[]\n");
    let forced = w.run(&["ledger", "watch", "--once", "--force"]);
    assert_eq!(forced.code, 0, "{}", forced.err);
    assert_eq!(
        forced.out,
        "dev1 T-1: dead (round 0): the agent process is gone\n"
    );
    let status = w.ok(&["ledger", "show", "T-1"]);
    assert!(status.starts_with("T-1 queued: Ticket One\n"), "{status}");
    assert!(status.contains("Attempt 1: dev1"), "{status}");
}

#[test]
fn watch_once_json_lists_each_checked_worker() {
    let (w, id) = world_with_a_claimed_task();
    let forced = w.run(&["ledger", "watch", "--once", "--force", "--json"]);
    assert_eq!(forced.code, 0, "{}", forced.err);
    let checked = json(&forced.out);
    let list = checked.as_array().unwrap();
    assert_eq!(list.len(), 1, "{checked}");
    assert_eq!(list[0]["worker_id"], id.as_str());
    assert_eq!(list[0]["role"], "dev1");
    assert_eq!(list[0]["task"], "T-1");
    assert_eq!(list[0]["verdict"], "dead");
    assert_eq!(list[0]["note"], "the agent process is gone");
}

#[test]
fn a_pass_of_the_watchdog_reads_no_plugin_folder() {
    let (w, _) = claimed_task_in(World::at("2026-12-01T10:00:00Z"));
    let plugins = w.tmp.path().join("home/.claude/plugins");
    std::fs::create_dir_all(plugins.join("cache")).unwrap();
    let unread = mark_unread(&plugins);

    let pass = w.run(&["ledger", "watch", "--once"]);

    assert_eq!(
        (pass.code, pass.err.as_str()),
        (0, "horch: HORCH_NOW is set\n")
    );
    assert_eq!(accessed(&plugins), unread, "the pass read the folder");
    std::fs::read_dir(&plugins).unwrap().for_each(drop);
    assert_ne!(
        accessed(&plugins),
        unread,
        "this disk records no access time, so the test cannot see a read"
    );
}

fn mark_unread(folder: &Path) -> SystemTime {
    let long_ago = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
    let times = FileTimes::new().set_accessed(long_ago);
    File::open(folder).unwrap().set_times(times).unwrap();
    accessed(folder)
}

fn accessed(folder: &Path) -> SystemTime {
    std::fs::metadata(folder).unwrap().accessed().unwrap()
}

#[test]
fn ensure_starts_a_quiet_watchdog_once() {
    let (w, _) = world_with_a_claimed_task();
    let started = w.run_env(None, false, &["ledger", "auto-spawn", "resume"]);
    assert_eq!(started.code, 0, "{}", started.err);
    assert!(
        started.err.starts_with(
            "horch: warning: the watchdog of run r1 was not running; started it (PID "
        ),
        "{}",
        started.err
    );
    let again = w.run_env(None, false, &["ledger", "auto-spawn", "resume"]);
    assert!(!again.err.contains("started it"), "{}", again.err);
    w.ok(&["ledger", "run", "close", "--abandon", "test over"]);
}

#[test]
fn ensure_starts_nothing_with_the_watchdog_off_or_without_a_ledger() {
    let (w, _) = world_with_a_claimed_task();
    let off = w.run_env(None, true, &["ledger", "auto-spawn", "resume"]);
    assert!(!off.err.contains("watchdog"), "{}", off.err);
    let bare = World::new();
    let none = bare.run_env(None, false, &["teammates"]);
    assert_eq!(none.code, 0);
    assert!(!none.err.contains("watchdog"), "{}", none.err);
    assert!(!bare.tmp.path().join("home/.horch/ledger.sqlite3").exists());
}
