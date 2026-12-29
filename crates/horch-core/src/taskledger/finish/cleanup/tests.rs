use crate::clock::civil::TimeDelta;

use super::*;
use crate::taskledger::finish;
use crate::taskledger::finish::land::tests::{git, World, RUN_BRANCH};
use crate::taskledger::model::{StepName, StepStatus};

fn stale_world() -> (World, WorktreeRow, PathBuf) {
    let w = World::shaped(|_| {});
    w.remove_feature_commit();
    let other = w._tmp.path().canonicalize().unwrap().join("other");
    git(
        &w.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            &other.to_string_lossy(),
        ],
    );
    std::fs::remove_dir_all(&other).unwrap();
    std::fs::remove_dir_all(&w.wt).unwrap();
    let row = w.row();
    (w, row, other)
}

fn listed(w: &World, dir: &Path) -> bool {
    git(&w.root, &["worktree", "list", "--porcelain"])
        .lines()
        .any(|l| l == format!("worktree {}", dir.display()))
}

#[test]
fn fu_a25_cleanup_removes_the_stale_entry_of_a_gone_folder_and_its_branch() {
    let (w, row, other) = stale_world();

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Passed, "{o:?}");
    assert!(!listed(&w, &w.wt));
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
    assert!(listed(&w, &other), "another missing worktree stays");
}

#[test]
fn fu_a25_a_locked_stale_entry_fails_cleanup_and_the_retry_removes_it_once_unlocked() {
    let (mut w, row, _) = stale_world();
    git(&w.root, &["worktree", "lock", &row.path]);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Failed, "{o:?}");
    assert!(o.note.contains("git worktree remove:"), "{o:?}");
    assert!(listed(&w, &w.wt), "a locked worktree is never forced");
    git(&w.root, &["worktree", "unlock", &row.path]);
    let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
}

#[test]
fn fu_a25_finish_after_the_watchdog_cleaned_the_worktree_completes() {
    let mut w = World::new("true");
    w.set_steps(&[StepName::Land, StepName::Cleanup]);
    let row = w.row();
    git(&w.root, &["worktree", "lock", &row.path]);
    let r = w.finish();
    assert_eq!(r.stopped_at.as_deref(), Some("cleanup"), "{r:?}");
    git(&w.root, &["worktree", "unlock", &row.path]);
    let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
    assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");

    let r = finish::finish(&mut w.store, &w.tools, &w.worker).unwrap();

    assert!(r.complete, "{r:?}");
    let cleanup = r.steps.iter().find(|s| s.name == "cleanup").unwrap();
    assert_eq!(cleanup.status, "passed", "{cleanup:?}");
}

fn locked_world() -> (World, WorktreeRow) {
    let (w, row, _) = stale_world();
    git(&w.root, &["worktree", "lock", &row.path]);
    let failed = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();
    assert_eq!(failed.status, StepStatus::Failed, "{failed:?}");
    (w, row)
}

fn retry_at(w: &World, now: DateTime<Utc>) -> Vec<StepStatus> {
    retry_cleanup_at(&w.store, &w.tools.git, now)
        .unwrap()
        .into_iter()
        .map(|(_, outcome)| outcome.status)
        .collect()
}

fn failure_events(w: &World) -> Vec<String> {
    let mut stmt = w
        .store
        .conn()
        .prepare("SELECT text FROM events WHERE kind = ?1 ORDER BY event_id")
        .unwrap();
    let texts = stmt
        .query_map([EventKind::CleanupFailed.as_str()], |r| r.get(0))
        .unwrap();
    texts.collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn a_cleanup_that_fails_20_times_with_the_same_reason_writes_1_event() {
    let (w, _) = locked_world();
    let start = clock::now();

    for hour in 0..20 {
        let tried = retry_at(&w, start + TimeDelta::hours(hour));
        assert_eq!(tried, [StepStatus::Failed], "hour {hour}");
    }

    let events = failure_events(&w);
    assert_eq!(events.len(), 1, "{events:?}");
}

#[test]
fn a_cleanup_that_fails_with_a_new_reason_writes_1_more_event() {
    let (w, row) = locked_world();
    git(&w.root, &["worktree", "unlock", &row.path]);
    git(
        &w.root,
        &["worktree", "lock", "--reason", "on a usb disk", &row.path],
    );

    assert_eq!(retry_at(&w, clock::now()), [StepStatus::Failed]);

    let events = failure_events(&w);
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(events[1].contains("on a usb disk"), "{events:?}");
    assert_eq!(w.row().reason.as_deref(), Some(events[1].as_str()));
}

#[test]
fn a_failed_cleanup_is_tried_again_only_after_1_hour() {
    let (w, row) = locked_world();
    let first = clock::now();
    assert_eq!(retry_at(&w, first), [StepStatus::Failed]);
    git(&w.root, &["worktree", "unlock", &row.path]);

    assert_eq!(retry_at(&w, first + TimeDelta::seconds(30)), []);
    assert_eq!(retry_at(&w, first + TimeDelta::seconds(3599)), []);
    assert!(listed(&w, &w.wt), "no try inside the hour");

    let due = first + TimeDelta::hours(1);
    assert_eq!(retry_at(&w, due), [StepStatus::Passed]);
    assert!(!listed(&w, &w.wt));
}
