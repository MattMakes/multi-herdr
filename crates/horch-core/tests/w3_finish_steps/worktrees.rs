use std::path::Path;

use horch_core::taskledger::finish::{self, WorktreeRow};
use horch_core::taskledger::model::{StepName, WorktreeMode};
use horch_core::taskledger::worktree_ops;

use super::{git, worker, World, BRANCH, RUN_BRANCH};

#[test]
fn worktree_new_refuses_a_shared_task_and_returns_an_existing_worktree() {
    let mut w = World::new(&[StepName::Land], false);
    let shared = w.claimed("opus", |t| t.worktree_mode = WorktreeMode::Shared);
    let e = finish::worktree_new(&mut w.store, &w.tools.git, &shared, "x").unwrap_err();
    assert_eq!(
        e.to_string(),
        "T-1 works in the shared checkout; it has no worktree"
    );
    let id = w.claimed("opus", |_| {});
    std::fs::create_dir_all(w.root.join(".worktrees/T2-taken")).unwrap();
    let e = finish::worktree_new(&mut w.store, &w.tools.git, &id, "taken").unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "{} exists but the ledger has no row for it; pick another name",
            w.root.join(".worktrees/T2-taken").display()
        )
    );
    let first = finish::worktree_new(&mut w.store, &w.tools.git, &id, "Feat B!").unwrap();
    assert_eq!(first.branch, "fleet/r1-T2-feat-b");
    assert_eq!(first.base, RUN_BRANCH);
    assert_eq!(first.base_commit.as_deref(), Some(w.base.as_str()));
    assert_eq!(first.status, "open");
    assert!(Path::new(&first.path).ends_with(".worktrees/T2-feat-b"));
    let run = w.run.clone();
    w.store
        .immediate(|tx| {
            tx.execute(
                "UPDATE tasks SET status = 'queued', current_worker_id = NULL WHERE seq = 2",
                [],
            )?;
            tx.execute(
                "UPDATE workers SET status = 'stopped' WHERE worker_id = ?1",
                [&id],
            )?;
            Ok(())
        })
        .unwrap();
    let next = w.store.immediate(|tx| worker(tx, &run, "opus")).unwrap();
    let again = finish::worktree_new(&mut w.store, &w.tools.git, &next, "other").unwrap();
    assert_eq!(again.worktree_id, first.worktree_id);
    assert_eq!(again.worker_id.as_deref(), Some(next.as_str()));
}

#[test]
fn a_step_row_reads_back_every_column() {
    let mut w = World::new(&[StepName::Check], false);
    let (id, path) = w.task(Some("true"), "feature.txt");
    w.finish(&id);
    let task = w.worktree().task_id.unwrap();
    let steps = finish::steps_of(w.store.conn(), &task, &id).unwrap();
    assert_eq!(steps.len(), 1);
    let s = &steps[0];
    assert_eq!(
        (s.seq, s.name.as_str(), s.status.as_str(), s.rounds),
        (1, "check", "passed", 1)
    );
    assert_eq!(
        s.evidence_path.as_deref(),
        Some(w.log(&id, "1-check.log").to_string_lossy().as_ref())
    );
    assert_eq!(s.verdict.as_deref(), Some("exit 0"));
    assert_eq!(s.review_task_ids, None);
    assert_eq!(
        s.judged_rev.as_deref(),
        Some(git(&path, &["rev-parse", "HEAD^{tree}"]).as_str())
    );
    assert!(s.started_at.is_some() && s.ended_at.is_some());
    assert_eq!(s.note.as_deref(), Some("`true` passed"));
    let wt = w.worktree();
    assert_eq!(wt.task_id.as_deref(), Some(task.as_str()));
    assert_eq!(wt.worker_id.as_deref(), Some(id.as_str()));
    assert_eq!(wt.repo_root, w.root.to_string_lossy());
    assert_eq!(wt.path, path.to_string_lossy());
    assert_eq!(wt.branch, BRANCH);
    assert_eq!(wt.landed_commit, None);
    assert_eq!(wt.bytes_on_disk, None);
    assert_eq!(wt.reason, None);
}

fn dropped(
    w: &mut World,
    name: &str,
    reason: &str,
    keep_branch: bool,
) -> anyhow::Result<WorktreeRow> {
    let run_id = w.run.run_id.clone();
    worktree_ops::drop_worktree(
        &mut w.store,
        &w.tools.git,
        &run_id,
        name,
        reason,
        keep_branch,
    )
}

#[test]
fn a_drop_refuses_an_empty_reason_a_dirty_tree_and_a_stash_and_removes_nothing() {
    let mut w = World::new(&[StepName::Land], false);
    let (_id, path) = w.task(None, "feature.txt");

    let err = dropped(&mut w, "T1-feat", "  ", true).unwrap_err();
    assert_eq!(err.to_string(), "give a nonempty --reason");
    assert!(path.is_dir(), "an empty reason removed the folder");

    std::fs::write(path.join("scratch.txt"), "x\n").unwrap();
    let err = dropped(&mut w, "T1-feat", "cleanup", true).unwrap_err();
    assert_eq!(
        err.to_string(),
        "worktree has uncommitted or untracked changes; nothing removed"
    );
    assert!(path.is_dir(), "a dirty tree was removed");

    git(
        &path,
        &[
            "stash",
            "push",
            "--include-untracked",
            "--quiet",
            "-m",
            "parked",
        ],
    );
    let err = dropped(&mut w, "T1-feat", "cleanup", true).unwrap_err();
    assert_eq!(
        err.to_string(),
        "worktree branch has a stash; nothing removed"
    );
    assert!(path.is_dir(), "a stash was lost with its worktree");
    assert_eq!(w.worktree().status, "open");

    git(&path, &["stash", "drop", "--quiet"]);
    let row = dropped(&mut w, "T1-feat", "cleanup", true).unwrap();
    assert!(!path.exists());
    assert_eq!(
        (row.status.as_str(), row.reason.as_deref()),
        ("abandoned", Some("cleanup"))
    );
    git(&w.root, &["rev-parse", "--verify", BRANCH]);
}

#[test]
fn a_drop_refuses_an_unknown_name_and_a_worktree_on_another_branch() {
    let mut w = World::new(&[StepName::Land], false);
    let (_id, path) = w.task(None, "feature.txt");

    let err = dropped(&mut w, "nope", "cleanup", true).unwrap_err();
    assert_eq!(
        err.to_string(),
        "expected one registered worktree named nope, found 0"
    );

    git(&path, &["checkout", "--quiet", "-b", "elsewhere"]);
    for keep_branch in [true, false] {
        let err = dropped(&mut w, "T1-feat", "cleanup", keep_branch).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "worktree is on elsewhere, not its recorded branch {BRANCH}; nothing removed (including with --keep-branch)"
            ),
            "keep_branch {keep_branch}"
        );
    }
    assert!(path.is_dir());
}
