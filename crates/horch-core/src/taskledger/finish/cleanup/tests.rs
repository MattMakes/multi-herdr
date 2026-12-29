use crate::clock::civil::TimeDelta;

use super::*;
use crate::taskledger::finish;
use crate::taskledger::finish::land::tests::{git, World, RUN_BRANCH};
use crate::taskledger::model::{StepName, StepStatus, WorkKind, WorkerStatus};
use crate::taskledger::tasks;
use crate::taskledger::workers::{self, NewWorker};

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

fn landed_world() -> (World, WorktreeRow) {
    let w = World::new("true");
    let run_ref = format!("refs/heads/{RUN_BRANCH}");
    git(&w.root, &["update-ref", &run_ref, &w.head()]);
    let row = w.row();
    (w, row)
}

fn hold_config_lock(w: &World) {
    std::fs::write(w.root.join(".git/config.lock"), "").unwrap();
}

#[test]
fn cleanup_deletes_a_landed_branch_while_another_process_holds_the_config_lock() {
    let (w, row) = landed_world();
    hold_config_lock(&w);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Passed, "{o:?}");
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
}

#[test]
fn cleanup_keeps_a_branch_with_a_commit_that_is_not_on_the_run_branch() {
    let w = World::new("true");
    let row = w.row();
    let tip = w.head();
    git(&w.root, &["worktree", "remove", &row.path]);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Failed, "{o:?}");
    assert!(o.note.contains("1 commits on"), "{o:?}");
    assert_eq!(git(&w.root, &["rev-parse", &row.branch]), tip);
}

#[test]
fn cleanup_keeps_a_branch_that_the_main_checkout_uses() {
    let (w, row) = landed_world();
    git(&w.root, &["worktree", "remove", &row.path]);
    git(&w.root, &["switch", "--quiet", &row.branch]);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Failed, "{o:?}");
    assert!(o.note.contains("is checked out in"), "{o:?}");
    assert!(w.tools.git.branch_exists(&w.root, &row.branch));
}

fn with_upstream(w: &World, row: &WorktreeRow) {
    for branch in [row.branch.as_str(), "main"] {
        git(
            &w.root,
            &["branch", "--set-upstream-to", RUN_BRANCH, branch],
        );
    }
}

#[test]
fn cleanup_removes_the_config_section_of_its_branch_only() {
    let (w, row) = landed_world();
    with_upstream(&w, &row);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Passed, "{o:?}");
    let config = git(&w.root, &["config", "--local", "--list"]);
    assert!(!config.contains(&row.branch), "{config}");
    assert!(config.contains("branch.main.merge"), "{config}");
}

#[test]
fn cleanup_reports_a_config_section_that_it_could_not_remove() {
    let (w, row) = landed_world();
    with_upstream(&w, &row);
    hold_config_lock(&w);

    let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

    assert_eq!(o.status, StepStatus::Passed, "{o:?}");
    assert!(o.note.contains("git config --remove-section"), "{o:?}");
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
}

fn drop_it(w: &mut World) -> Result<WorktreeRow> {
    let id = w.row().worktree_id;
    let run = w.run.run_id.clone();
    worktree_ops::drop_worktree(&mut w.store, &w.tools.git, &run, &id, "unused", false)
}

fn hold_branch_lock(w: &World, row: &WorktreeRow) -> PathBuf {
    let lock = w.root.join(format!(".git/refs/heads/{}.lock", row.branch));
    std::fs::write(&lock, "").unwrap();
    lock
}

#[test]
fn a_drop_deletes_a_branch_that_is_on_the_run_branch_and_not_on_the_checked_out_one() {
    let (mut w, row) = landed_world();

    let dropped = drop_it(&mut w).unwrap();

    assert_eq!(dropped.reason.as_deref(), Some("unused"));
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
}

#[test]
fn a_drop_reports_a_branch_that_it_could_not_delete_and_can_run_again() {
    let (mut w, row) = landed_world();
    let lock = hold_branch_lock(&w, &row);

    let refused = drop_it(&mut w).unwrap_err().to_string();

    assert!(refused.contains("git update-ref -d"), "{refused}");
    assert_eq!(w.row().status, "open");
    std::fs::remove_file(lock).unwrap();
    assert_eq!(drop_it(&mut w).unwrap().status, "abandoned");
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
}

#[test]
fn the_broker_drops_a_worktree_with_no_landed_work_whose_folder_is_gone() {
    let (w, row, _) = stale_world();

    let request = removal_request(&w.tools.git, &row, Some(RUN_BRANCH)).unwrap();

    assert!(matches!(request, Request::WorktreeDrop { .. }));
}

#[test]
fn the_broker_drops_a_worktree_that_only_moved_forward_with_a_known_run_branch() {
    let w = World::without_commit(|_| {});
    w.move_run_branch();
    git(&w.wt, &["merge", "--quiet", RUN_BRANCH]);
    let row = w.row();

    let known = removal_request(&w.tools.git, &row, Some(RUN_BRANCH)).unwrap();
    let unknown = removal_request(&w.tools.git, &row, None).unwrap();

    assert!(matches!(known, Request::WorktreeDrop { .. }), "{known:?}");
    assert!(matches!(unknown, Request::WorktreeRemove {}), "{unknown:?}");
}

fn rounds(r: &finish::FinishReport, name: &str) -> i64 {
    r.steps.iter().find(|s| s.name == name).unwrap().rounds
}

fn finish_again(w: &mut World) -> finish::FinishReport {
    finish::finish(&mut w.store, &w.tools, &w.worker).unwrap()
}

fn move_the_main_checkout_to_another_tree(w: &World) {
    std::fs::write(w.root.join("other.txt"), "other\n").unwrap();
    git(&w.root, &["add", "other.txt"]);
    git(&w.root, &["commit", "--quiet", "-m", "other"]);
}

fn report_task_with_a_failed_cleanup() -> (World, PathBuf) {
    let mut w = World::shaped(|t| {
        t.land_check = Some("true".into());
        t.work_kind = Some(WorkKind::Report);
    });
    w.remove_feature_commit();
    w.set_steps(&[StepName::Land, StepName::Pr, StepName::Cleanup]);
    move_the_main_checkout_to_another_tree(&w);
    let lock = hold_branch_lock(&w, &w.row());
    let r = w.finish();
    assert_eq!(r.stopped_at.as_deref(), Some("cleanup"), "{r:?}");
    assert!(!w.wt.exists());
    (w, lock)
}

fn assert_only_cleanup_ran(r: &finish::FinishReport) {
    assert!(r.complete, "{r:?}");
    assert_eq!((rounds(r, "land"), rounds(r, "pr")), (1, 1));
    assert_eq!(rounds(r, "cleanup"), 2);
}

#[test]
fn a_2nd_finish_of_a_report_task_runs_only_the_cleanup() {
    let (mut w, lock) = report_task_with_a_failed_cleanup();
    let branch = w.row().branch;
    std::fs::remove_file(lock).unwrap();

    let r = finish_again(&mut w);

    assert_only_cleanup_ran(&r);
    assert!(!w.tools.git.branch_exists(&w.root, &branch));
}

#[test]
fn a_2nd_finish_passes_after_the_watchdog_removed_the_worktree_of_a_report_task() {
    let (mut w, lock) = report_task_with_a_failed_cleanup();
    std::fs::remove_file(lock).unwrap();
    let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
    assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");

    assert_only_cleanup_ran(&finish_again(&mut w));
}

fn landed_task_that_the_watchdog_cleaned() -> (World, String) {
    let mut w = World::new("true");
    let before = git(&w.root, &["rev-parse", RUN_BRANCH]);
    w.set_steps(&[StepName::Land, StepName::Cleanup]);
    let lock = hold_branch_lock(&w, &w.row());
    assert_eq!(w.finish().stopped_at.as_deref(), Some("cleanup"));
    std::fs::remove_file(lock).unwrap();
    let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
    assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");
    (w, before)
}

#[test]
fn a_2nd_finish_does_not_land_again_while_the_run_branch_holds_the_landed_commit() {
    let (mut w, _) = landed_task_that_the_watchdog_cleaned();

    let r = finish_again(&mut w);

    assert!(r.complete, "{r:?}");
    assert_eq!(rounds(&r, "land"), 1);
}

#[test]
fn a_2nd_finish_lands_again_when_the_run_branch_lost_the_landed_commit() {
    let (mut w, before) = landed_task_that_the_watchdog_cleaned();
    git(
        &w.root,
        &["update-ref", &format!("refs/heads/{RUN_BRANCH}"), &before],
    );

    let r = finish_again(&mut w);

    assert_eq!(r.stopped_at.as_deref(), Some("land"), "{r:?}");
    assert_eq!(rounds(&r, "land"), 2);
}

fn landed_and_cleaned_task_of_a_new_worker() -> (World, String) {
    let mut w = World::new("true");
    let before = git(&w.root, &["rev-parse", RUN_BRANCH]);
    w.set_steps(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert!(!w.wt.exists());
    let (task, ended) = (w.task_id(), w.worker.clone());
    let next = NewWorker {
        run_id: w.run.run_id.clone(),
        persona: "opus".into(),
        ..Default::default()
    };
    let claimed = w.store.immediate(|tx| {
        workers::end(tx, &ended, WorkerStatus::Incomplete, "agent exited", None)?;
        tasks::requeue(tx, &task, "agent exited")?;
        let worker = workers::insert(tx, &next)?;
        tasks::claim(tx, &worker)?;
        Ok(worker)
    });
    w.worker = claimed.unwrap();
    assert_eq!(w.task_id(), task);
    (w, before)
}

#[test]
fn a_new_worker_finishes_a_landed_task_whose_worktree_is_gone() {
    let (mut w, _) = landed_and_cleaned_task_of_a_new_worker();
    let landed = git(&w.root, &["rev-parse", RUN_BRANCH]);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(r.steps[0].status, StepStatus::NotApplicable.as_str());
    assert_eq!(r.steps[1].verdict.as_deref(), Some(landed.as_str()));
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), landed);
}

#[test]
fn a_new_worker_gets_no_pass_when_the_run_branch_lost_the_landed_commit() {
    let (mut w, before) = landed_and_cleaned_task_of_a_new_worker();
    git(
        &w.root,
        &["update-ref", &format!("refs/heads/{RUN_BRANCH}"), &before],
    );

    let r = w.finish();

    assert_eq!(r.stopped_at.as_deref(), Some("check"), "{r:?}");
    assert!(r.message.contains("is gone"), "{r:?}");
}

#[test]
fn a_finish_refuses_a_task_that_never_landed_and_whose_worktree_is_gone() {
    let mut w = World::new("true");
    w.set_steps(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    git(&w.root, &["worktree", "lock", w.wt.to_str().unwrap()]);
    std::fs::remove_dir_all(&w.wt).unwrap();
    let branch = w.row().branch;

    let r = w.finish();

    assert!(!r.complete, "{r:?}");
    assert_eq!(r.stopped_at.as_deref(), Some("check"), "{r:?}");
    assert!(r.message.contains("is gone"), "{r:?}");
    assert!(w.tools.git.branch_exists(&w.root, &branch));
}

fn world_without_git_file() -> (World, WorktreeRow) {
    let (w, row) = landed_world();
    std::fs::remove_file(Path::new(&row.path).join(".git")).unwrap();
    (w, row)
}

#[test]
fn a_folder_without_its_git_file_is_recorded_1_time_as_a_failed_cleanup() {
    let (w, row) = world_without_git_file();
    let start = clock::now();

    let first = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();
    for hour in 0..5 {
        let retried = retry_at(&w, start + TimeDelta::hours(hour));
        assert_eq!(retried, [StepStatus::Failed]);
    }

    assert!(first.note.contains("has no .git file"), "{}", first.note);
    assert_eq!(w.row().status, "cleanup_failed");
    let events = failure_events(&w);
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(events[0].contains(&row.path), "{events:?}");
    assert!(Path::new(&row.path).join("feature.txt").is_file());
}

#[test]
fn a_folder_without_its_git_file_does_not_stop_the_cleanup_of_the_others() {
    let (w, row) = world_without_git_file();
    let other = w.root.join(".worktrees/T2-other");
    let path = other.to_string_lossy();
    git(
        &w.root,
        &["worktree", "add", "-q", "-b", "T2-other", &path, RUN_BRANCH],
    );
    remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();
    w.store
        .conn()
        .execute(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, origin, created_at)
             SELECT 'zz-other', task_id, repo_root, ?1, 'T2-other', base, status, origin, '9999-01-01T00:00:00Z'
             FROM worktrees WHERE worktree_id = ?2",
            [&path, row.worktree_id.as_str()],
        )
        .unwrap();

    let mut verdicts = retry_at(&w, clock::now());

    verdicts.sort_by_key(|status| *status == StepStatus::Failed);
    assert_eq!(verdicts, [StepStatus::Passed, StepStatus::Failed]);
    assert!(!other.exists());
}

#[test]
fn a_finish_that_died_after_it_deleted_the_branch_finishes_again() {
    let mut w = World::new("true");
    w.set_steps(&[StepName::Land, StepName::Cleanup]);
    let id = w.row().worktree_id;
    assert!(w.finish().complete);
    let died_before_the_record = [
        "UPDATE worktrees SET status = 'landed', cleaned_at = NULL WHERE worktree_id = ?1",
        "UPDATE task_steps SET status = 'running' WHERE name = 'cleanup' AND ?1 <> ''",
    ];
    for sql in died_before_the_record {
        assert_eq!(w.store.conn().execute(sql, [&id]).unwrap(), 1, "{sql}");
    }

    let r = finish_again(&mut w);

    assert!(r.complete, "{r:?}");
    assert_eq!(rounds(&r, "land"), 1);
    let row = finish::worktree(w.store.conn(), &id).unwrap();
    assert_eq!(row.status, "cleaned");
}

fn recorded_texts(w: &World) -> Vec<String> {
    let mut stmt = w
        .store
        .conn()
        .prepare("SELECT evidence_path, sha256 FROM run_files ORDER BY rowid")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap();
    rows.map(|row| {
        let (path, sha256) = row.unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(crate::digest::sha256_bytes(&bytes).hex(), sha256, "{path}");
        String::from_utf8(bytes).unwrap()
    })
    .collect()
}

fn write_report(dir: &Path, text: &str) -> PathBuf {
    let file = dir.join("ai_docs/report.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    file
}

fn world_that_ignores_ai_docs() -> World {
    let w = World::new("true");
    w.set_steps(&[StepName::Land, StepName::Cleanup]);
    let info = w.root.join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), "ai_docs/\n").unwrap();
    w
}

#[test]
fn an_output_with_the_name_of_an_archived_report_keeps_both_texts() {
    let mut w = world_that_ignores_ai_docs();
    write_report(&w.wt, "of the worktree");
    assert!(w.finish().complete);
    let output = write_report(&w.root, "of the main checkout");

    finish::complete_with_outputs(&mut w.store, &w.worker, "done", None, &[output]).unwrap();

    assert_eq!(
        recorded_texts(&w),
        ["of the worktree", "of the main checkout"]
    );
}

#[test]
fn an_output_below_an_archived_file_is_refused() {
    let mut w = world_that_ignores_ai_docs();
    let archived = Path::new(&w.task_id()).join("artifacts/ai_docs");
    evidence::write_evidence(&w.tools.evidence_root, &archived, b"a file").unwrap();
    std::fs::remove_dir_all(w.wt.join("ai_docs")).ok();
    assert!(w.finish().complete);
    let output = write_report(&w.root, "below a file");

    let r = finish::complete_with_outputs(&mut w.store, &w.worker, "done", None, &[output]);

    assert!(format!("{:#}", r.unwrap_err()).contains("recording the output"));
}

#[test]
fn a_cleanup_keeps_the_output_of_an_earlier_attempt() {
    let mut w = world_that_ignores_ai_docs();
    let earlier = Path::new(&w.task_id()).join("artifacts/ai_docs/report.md");
    evidence::write_evidence(&w.tools.evidence_root, &earlier, b"of attempt 1").unwrap();
    write_report(&w.wt, "of attempt 2");

    assert!(w.finish().complete);

    assert_eq!(recorded_texts(&w), ["of attempt 2"]);
    let kept = std::fs::read(w.tools.evidence_root.join(&earlier)).unwrap();
    assert_eq!(kept, b"of attempt 1");
}

#[test]
fn a_cleanup_whose_repository_is_gone_is_recorded_and_does_not_stop_the_others() {
    let (w, row) = landed_world();
    let failed = WorktreeStatus::CleanupFailed.as_str();
    let conn = w.store.conn();
    conn.execute(
        "UPDATE worktrees SET status = ?1 WHERE worktree_id = ?2",
        [failed, &row.worktree_id],
    )
    .unwrap();
    let gone = w._tmp.path().join("gone");
    conn.execute(
        "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, origin, created_at)
         SELECT 'gone', task_id, ?1, ?1 || '/.worktrees/a', branch, base, status, origin, '2000-01-01T00:00:00Z'
         FROM worktrees WHERE worktree_id = ?2",
        [&*gone.to_string_lossy(), &row.worktree_id],
    )
    .unwrap();

    let verdicts = retry_at(&w, clock::now());

    assert_eq!(verdicts, [StepStatus::Failed, StepStatus::Passed]);
    assert!(!w.wt.exists());
    let events = failure_events(&w);
    assert_eq!(events.len(), 1, "{events:?}");
    let recorded = finish::worktree(conn, "gone").unwrap();
    assert_eq!(recorded.reason.as_deref(), Some(events[0].as_str()));
}
