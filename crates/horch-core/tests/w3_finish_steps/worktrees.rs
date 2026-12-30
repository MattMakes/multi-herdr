use std::path::Path;

use horch_core::taskledger::finish::{self, WorktreeRow};
use horch_core::taskledger::model::{StepName, WorktreeMode};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{prestage, worktree_ops};

use super::{commit, git, step, worker, World, BRANCH, RUN_BRANCH};

#[test]
fn worktree_new_refuses_a_shared_task_and_returns_an_existing_worktree() {
    let mut w = World::new(&[StepName::Land], false);
    let shared = w.claimed("opus", |t| t.worktree_mode = WorktreeMode::Shared);
    let e = finish::worktree_new_in(&mut w.store, &w.tools.git, &shared, "x", None).unwrap_err();
    assert_eq!(
        e.to_string(),
        "T-1 works in the shared checkout; it has no worktree"
    );
    let id = w.claimed("opus", |_| {});
    std::fs::create_dir_all(w.root.join(".worktrees/T2-taken")).unwrap();
    let e = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "taken", None).unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "{} exists but the ledger has no row for it; pick another name",
            w.root.join(".worktrees/T2-taken").display()
        )
    );
    let first = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "Feat B!", None).unwrap();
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
    let again = finish::worktree_new_in(&mut w.store, &w.tools.git, &next, "other", None).unwrap();
    assert_eq!(again.worktree_id, first.worktree_id);
    assert_eq!(again.worker_id.as_deref(), Some(next.as_str()));
}

#[test]
fn a_requeued_task_gets_its_worktree_name_again_with_a_suffix() {
    for (name, keep_branch) in [("feat", false), ("feat", true), (&"x".repeat(45), false)] {
        let mut w = World::new(&[StepName::Land], false);
        let mut id = w.claimed("opus", |_| {});
        let first = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, name, None).unwrap();

        for n in [2, 3] {
            let open = finish::worktree_of(w.store.conn(), first.task_id.as_deref().unwrap())
                .unwrap()
                .unwrap();
            dropped(&mut w, &open.worktree_id, "attempt failed", keep_branch).unwrap();
            id = next_attempt(&mut w, &id);
            let again =
                finish::worktree_new_in(&mut w.store, &w.tools.git, &id, name, None).unwrap();

            assert_eq!(again.path, format!("{}-{n}", first.path));
            assert_eq!(again.branch, format!("{}-{n}", first.branch));
            assert!(Path::new(&again.path).is_dir());
        }
        let kept = finish::worktree(w.store.conn(), &first.worktree_id).unwrap();
        assert_eq!((kept.status.as_str(), kept.path), ("abandoned", first.path));
    }
}

#[test]
fn a_requeued_task_gets_its_name_again_after_the_cleanup_of_its_worktree() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |_| {});
    let first = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    dropped(&mut w, "T1-feat", "landed", false).unwrap();
    w.store
        .conn()
        .execute("UPDATE worktrees SET status = 'cleaned'", [])
        .unwrap();
    let next = next_attempt(&mut w, &id);

    let again = finish::worktree_new_in(&mut w.store, &w.tools.git, &next, "feat", None).unwrap();

    assert_eq!(again.path, format!("{}-2", first.path));
}

#[test]
fn a_requeued_task_gets_its_name_again_from_a_chosen_base() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |_| {});
    let first = create(&mut w, &id, "feat", Some("main"), false).unwrap();
    dropped(&mut w, "T1-feat", "attempt failed", false).unwrap();
    let next = next_attempt(&mut w, &id);

    let again = create(&mut w, &next, "feat", Some("main"), false).unwrap();

    assert_eq!(again.path, format!("{}-2", first.path));
    assert_eq!(again.branch, format!("{}-2", first.branch));
    dropped(&mut w, "feat-2", "done with it", false).unwrap();
}

#[test]
fn a_scratch_name_is_free_again_with_a_suffix_after_its_drop_only() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |_| {});
    let first = create(&mut w, &id, "spike", None, true).unwrap();
    let e = create(&mut w, &id, "spike", None, true).unwrap_err();
    assert_eq!(
        e.to_string(),
        "worktree path or branch already exists; pick another name"
    );
    dropped(&mut w, "spike", "attempt failed", false).unwrap();

    let again = create(&mut w, &id, "spike", None, true).unwrap();

    assert_eq!(again.path, format!("{}-2", first.path));
    assert_eq!(again.branch, format!("{}-2", first.branch));
    dropped(&mut w, "spike-2", "done with it", false).unwrap();
}

#[test]
fn a_group_gets_a_new_shared_worktree_after_the_old_one_is_gone() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |t| {
        t.worktree_group = Some("pair".into());
        t.own = vec!["a.rs".into()];
    });
    let first = create(&mut w, &id, "pair", None, false).unwrap();
    dropped(&mut w, "pair", "attempt failed", false).unwrap();
    let next = next_attempt(&mut w, &id);

    let again = create(&mut w, &next, "pair", None, false).unwrap();

    assert_eq!(again.path, format!("{}-2", first.path));
    assert_eq!(again.branch, format!("{}-2", first.branch));
    assert_eq!(again.group_name.as_deref(), Some("pair"));
}

#[test]
fn a_spawn_for_a_requeued_task_makes_its_worktree_with_a_suffix() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |_| {});
    let first = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    dropped(&mut w, "T1-feat", "attempt failed", false).unwrap();
    let spawned = unclaimed_next_attempt(&mut w, &id);

    let staged = prestage::prestage(&mut w.store, &w.tools.git, &spawned, &|_| "feat".into())
        .unwrap()
        .expect("a worktree");

    assert_eq!(
        staged.path.to_string_lossy(),
        format!("{}-2", first.path).as_str()
    );
    assert_eq!(w.worktree().branch, format!("{}-2", first.branch));
}

#[test]
fn a_worktree_row_that_cannot_be_written_leaves_no_worktree_and_no_branch() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |_| {});
    refuse_worktree_rows(&mut w);

    let e = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap_err();

    assert!(format!("{e:#}").contains("no row today"), "{e:#}");
    assert!(!w.root.join(".worktrees/T1-feat").exists());
    assert_eq!(git(&w.root, &["branch", "--list", BRANCH]), "");
    assert_eq!(
        git(&w.root, &["worktree", "list"]).lines().count(),
        1,
        "git still records the worktree"
    );
}

#[test]
fn a_second_worktree_is_checked_when_the_next_worker_found_the_first_one_gone() {
    let mut w = World::new(&[StepName::Check, StepName::Land, StepName::Cleanup], false);
    let (first_worker, _) = w.task(Some("test ! -f broken.txt"), "feature.txt");
    assert!(w.finish(&first_worker).complete);
    let next = next_attempt(&mut w, &first_worker);
    let r = w.finish(&next);
    assert_eq!(step(&r, "check").status, "not_applicable", "{r:?}");
    let second = finish::worktree_new_in(&mut w.store, &w.tools.git, &next, "more", None).unwrap();
    commit(Path::new(&second.path), "broken.txt", "x\n");

    let r = w.finish(&next);

    assert_eq!(r.stopped_at.as_deref(), Some("check"), "{r:?}");
}

#[test]
fn a_first_commit_after_a_finish_with_nothing_to_land_is_checked_and_lands() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let id = w.claimed("opus", |t| t.land_check = Some("true".into()));
    let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    let r = w.finish(&id);
    assert_eq!(step(&r, "land").status, "not_applicable", "{r:?}");
    let new = commit(Path::new(&wt.path), "feature.txt", "x\n");

    let r = w.finish(&id);

    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "check").rounds, 2, "{r:?}");
    assert_eq!(w.rev(RUN_BRANCH), new);
}

fn create(
    w: &mut World,
    worker_id: &str,
    name: &str,
    from: Option<&str>,
    scratch: bool,
) -> anyhow::Result<WorktreeRow> {
    worktree_ops::create(
        &mut w.store,
        &w.tools.git,
        worker_id,
        name,
        from,
        scratch,
        None,
    )
}

fn requeue(tx: &rusqlite::Transaction<'_>, worker_id: &str) -> anyhow::Result<()> {
    tx.execute(
        "UPDATE tasks SET status = 'queued', current_worker_id = NULL
         WHERE current_worker_id = ?1",
        [worker_id],
    )?;
    tx.execute(
        "UPDATE workers SET status = 'stopped' WHERE worker_id = ?1",
        [worker_id],
    )?;
    Ok(())
}

fn next_attempt(w: &mut World, worker_id: &str) -> String {
    let run = w.run.clone();
    w.store
        .immediate(|tx| {
            requeue(tx, worker_id)?;
            worker(tx, &run, "opus")
        })
        .unwrap()
}

fn unclaimed_next_attempt(w: &mut World, worker_id: &str) -> String {
    let next = NewWorker {
        run_id: w.run.run_id.clone(),
        persona: "opus".into(),
        ..Default::default()
    };
    w.store
        .immediate(|tx| {
            requeue(tx, worker_id)?;
            workers::insert(tx, &next)
        })
        .unwrap()
}

fn refuse_worktree_rows(w: &mut World) {
    w.store
        .immediate(|tx| {
            Ok(tx.execute_batch(
                "CREATE TRIGGER no_worktree_rows BEFORE INSERT ON worktrees
                 BEGIN SELECT RAISE(ABORT, 'no row today'); END;",
            )?)
        })
        .unwrap();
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
