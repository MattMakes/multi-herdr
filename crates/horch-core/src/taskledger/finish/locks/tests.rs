use std::path::PathBuf;

use super::*;
use crate::taskledger::finish::check::set_check_timeout;
use crate::taskledger::finish::group::Part;
use crate::taskledger::finish::land::tests::{git, land_note, World, RUN_BRANCH};
use crate::taskledger::finish::FinishReport;
use crate::taskledger::tasks;
use crate::taskledger::workers;

thread_local! {
    pub(super) static LOCK_WAIT: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
    pub(super) static LOCK_NOTICE: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

#[test]
fn trf_06_a_land_lock_wait_timeout_reopens_the_worktree() {
    let mut w = World::new("true");
    let tip = w.head();
    let moved = w.move_run_branch();
    let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
    LOCK_WAIT.with(|c| c.set(Some(Duration::from_millis(200))));
    let r = w.finish();
    LOCK_WAIT.with(|c| c.set(None));
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed");
    assert!(
        note.starts_with("the land lock stayed held for the whole 0 s wait; run finish again"),
        "{note}"
    );
    let row = w.row();
    assert_eq!(row.status, "open", "no landing row is left");
    assert_eq!(row.reason.as_deref(), Some(note.as_str()));
    assert_eq!(w.head(), tip, "the rebase is undone");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);
    drop(held);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(w.row().status, "landed");
}

const WAITED: &str = "waiting for the land lock; T-9 of other (PID 1) holds it";

fn land_log(w: &World) -> PathBuf {
    w.tools
        .evidence_root
        .join(w.task_id())
        .join(&w.worker)
        .join("1-land.log")
}

fn waits_in(text: &str) -> usize {
    text.lines().filter(|l| *l == WAITED).count()
}

fn release_after_waits(
    held: crate::fsx::DirLockGuard,
    log: PathBuf,
    waits: usize,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while waits_in(&std::fs::read_to_string(&log).unwrap_or_default()) < waits
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(held);
    })
}

fn land_after_a_held_lock(w: &mut World) -> FinishReport {
    let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
    let release = release_after_waits(held, land_log(w), 2);
    LOCK_WAIT.with(|c| c.set(Some(Duration::from_secs(30))));
    LOCK_NOTICE.with(|c| c.set(Some(Duration::from_millis(20))));
    let r = w.finish();
    LOCK_WAIT.with(|c| c.set(None));
    LOCK_NOTICE.with(|c| c.set(None));
    release.join().unwrap();
    r
}

#[test]
fn lw_01_each_wait_for_the_land_lock_adds_a_line_to_the_land_log() {
    let mut w = World::new("true");
    let r = land_after_a_held_lock(&mut w);
    assert!(r.complete, "{r:?}");
    let log = std::fs::read_to_string(land_log(&w)).unwrap();
    assert!(waits_in(&log) >= 2, "{log}");
    let (_, note) = land_note(&r);
    assert!(log.ends_with(&format!("{note}\n")), "{log}");
}

#[test]
fn lw_02_the_first_wait_for_the_land_lock_records_1_progress_note() {
    let mut w = World::new("true");
    let r = land_after_a_held_lock(&mut w);
    assert!(r.complete, "{r:?}");
    let events =
        crate::taskledger::status::events(w.store.conn(), "task_id", &w.task_id()).unwrap();
    let notes: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "progress" && e.text == WAITED)
        .collect();
    assert_eq!(notes.len(), 1, "{events:?}");
    let log = std::fs::read_to_string(land_log(&w)).unwrap();
    assert!(waits_in(&log) >= 2, "later notices add no note: {log}");
}

#[test]
fn trf_06_the_land_lock_is_stale_after_the_check_timeout_plus_10_min() {
    let min = |m: u64| Duration::from_secs(m * 60);
    assert_eq!(lock_stale_age(CHECK_TIMEOUT), min(30));
    assert_eq!(lock_stale_age(min(120)), min(130));
    assert_eq!(
        lock_stale_age(min(48 * 60)),
        min(24 * 60 + 10),
        "capped at 24 h"
    );
    let w = World::new("true");
    let task_id = w.task_id();
    set_check_timeout(&w.tools.evidence_root, &task_id, min(120)).unwrap();
    let task = tasks::get(w.store.conn(), &task_id).unwrap();
    let worker = workers::get(w.store.conn(), &w.worker).unwrap();
    let cx = Ctx {
        tools: &w.tools,
        run: &w.run,
        task: &task,
        worker: &worker,
        worktree: Some(w.row()),
        dir: w.wt.clone(),
        root: w.root.clone(),
        evidence_dir: w.tools.evidence_root.join("ev"),
        seq: 1,
        default_check: None,
        part: Part::Alone,
    };
    let stale_after = |g: &crate::fsx::DirLockGuard| {
        let owner: serde_json::Value =
            serde_json::from_slice(&std::fs::read(g.path().join("owner")).unwrap()).unwrap();
        owner["stale_after_s"].as_u64()
    };
    let g = land_lock(&cx).unwrap();
    assert_eq!(stale_after(&g), Some(130 * 60), "the task's own timeout");
    drop(g);
    let g = repo_land_lock(&w.tools.evidence_root, &w.root, "triage").unwrap();
    assert_eq!(
        stale_after(&g),
        Some(30 * 60),
        "no task: the default timeout"
    );
}

#[test]
fn a_land_that_waits_names_the_holder() {
    let dir = tempfile::tempdir().unwrap();
    let every = Duration::from_millis(50);
    let take = |holder: &str, timeout: Duration, notice: &mut dyn FnMut(&str)| {
        let stale = Duration::from_secs(3600);
        take_lock(dir.path(), "land-x", holder, stale, every, timeout, |h| {
            notice(h);
            Ok(())
        })
    };
    let mut held = Some(take("T-3 of w1 (PID 7)", every, &mut |_| {}).unwrap());
    let mut seen = Vec::new();
    let r = take("T-4 of w2 (PID 8)", Duration::ZERO, &mut |h| {
        seen.push(h.to_string())
    });
    assert!(r.is_err(), "the lock is held");
    assert!(seen.is_empty(), "{seen:?}");
    let g = take("T-4 of w2 (PID 8)", Duration::from_secs(600), &mut |h| {
        seen.push(h.to_string());
        if seen.len() == 2 {
            held = None;
        }
    })
    .unwrap();
    assert_eq!(seen, vec!["T-3 of w1 (PID 7)"; 2], "1 line per wait");
    assert!(held.is_none());
    assert_eq!(
        std::fs::read_to_string(g.path().join("holder")).unwrap(),
        "T-4 of w2 (PID 8)\n"
    );
}
