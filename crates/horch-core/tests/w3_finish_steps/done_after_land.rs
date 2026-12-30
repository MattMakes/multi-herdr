use std::path::{Path, PathBuf};

use horch_core::taskledger::finish::{self, hooks};
use horch_core::taskledger::model::StepName;
use horch_core::taskledger::worktree_ops;

use super::{commit, git, report, World, BRANCH, RUN_BRANCH};

fn landed() -> (World, String, PathBuf) {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    (w, id, path)
}

fn done(w: &mut World, id: &str) -> anyhow::Result<finish::Completed> {
    hooks::before_done(&w.store, &w.tools, id)?;
    finish::complete(&mut w.store, id, "all done", None)
}

fn assert_closes(w: &mut World, id: &str) {
    let closed = done(w, id).unwrap();
    assert!(!closed.already && !closed.unlanded, "{closed:?}");
}

fn assert_closes_only_without(w: &mut World, id: &str, worktree: &Path) {
    commit(worktree, "late.txt", "x\n");
    let refused = done(w, id).unwrap_err().to_string();
    assert!(refused.contains("1 commit in the worktree"), "{refused}");
    git(worktree, &["reset", "--quiet", "--hard", "HEAD^"]);
    assert_closes(w, id);
}

fn squash_onto(w: &World, start: &str) {
    git(&w.root, &["switch", "--quiet", "-c", "rewrite", start]);
    git(&w.root, &["merge", "--quiet", "--squash", BRANCH]);
    git(&w.root, &["commit", "--quiet", "-m", "squashed"]);
    git(&w.root, &["branch", "-f", RUN_BRANCH, "rewrite"]);
}

#[test]
fn done_names_the_worktree_and_the_number_of_commits_that_did_not_land() {
    let (mut w, id, path) = landed();
    commit(&path, "second.txt", "x\n");
    commit(&path, "third.txt", "x\n");

    let refused = done(&mut w, &id).unwrap_err();

    assert_eq!(
        refused.to_string(),
        format!(
            "T-1 is not finished: 2 commits in the worktree {} did not land on {RUN_BRANCH}. \
             Run horch ledger finish to land the work. \
             Only if the work truly cannot land: horch ledger done --unlanded \"<reason>\" \"<summary>\"",
            path.display()
        )
    );
    assert!(w.finish(&id).complete);
    assert_closes(&mut w, &id);
}

#[test]
fn done_refuses_the_first_commit_after_a_finish_with_nothing_to_land() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |t| t.check_none = true);
    let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    assert!(w.finish(&id).complete);
    assert_closes_only_without(&mut w, &id, Path::new(&wt.path));
}

#[test]
fn done_closes_a_task_with_no_worktree() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", report);
    assert!(w.finish(&id).complete);
    assert_closes(&mut w, &id);
}

#[test]
fn done_closes_a_task_whose_worktree_is_parked() {
    let (mut w, id, path) = landed();
    commit(&path, "late.txt", "x\n");
    w.store
        .conn()
        .execute("UPDATE worktrees SET status = 'unlanded'", [])
        .unwrap();
    assert_closes(&mut w, &id);
}

#[test]
fn done_closes_a_task_whose_worktree_was_dropped_with_its_branch_kept() {
    let mut w = World::new(&[StepName::Land], false);
    let id = w.claimed("opus", |t| t.check_none = true);
    let git = w.tools.git.clone();
    let wt = worktree_ops::create(&mut w.store, &git, &id, "feat", None, false, None).unwrap();
    commit(Path::new(&wt.path), "feature.txt", "x\n");
    assert!(w.finish(&id).complete);
    commit(Path::new(&wt.path), "late.txt", "x\n");
    let run = w.run.run_id.clone();
    worktree_ops::drop_worktree(
        &mut w.store,
        &git,
        &run,
        &wt.worktree_id,
        "not needed",
        true,
    )
    .unwrap();
    assert!(git.branch_exists(&w.root, &wt.branch));
    assert_closes(&mut w, &id);
}

#[test]
fn done_closes_when_the_run_branch_holds_the_landed_work_as_a_squash() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    commit(&path, "feature.txt", "more work\n");
    assert!(w.finish(&id).complete);
    squash_onto(&w, "main");
    commit(&w.root, "feature.txt", "changed by a later task\n");
    git(&w.root, &["branch", "-f", RUN_BRANCH, "rewrite"]);
    assert_closes(&mut w, &id);
}

#[test]
fn done_counts_only_the_new_commit_after_a_landing_by_squash() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    commit(&path, "feature.txt", "more work\n");
    assert!(w.finish(&id).complete);
    squash_onto(&w, "main");
    assert_closes_only_without(&mut w, &id, &path);
}

#[test]
fn done_closes_when_the_late_commits_landed_by_hand_as_a_squash() {
    let (mut w, id, path) = landed();
    commit(&path, "late.txt", "x\n");
    commit(&path, "late.txt", "y\n");
    squash_onto(&w, RUN_BRANCH);
    assert_closes(&mut w, &id);
}

#[test]
fn done_closes_when_the_late_commit_landed_by_hand_as_a_rebased_copy() {
    let (mut w, id, path) = landed();
    commit(&path, "late.txt", "x\n");
    git(&w.root, &["switch", "--quiet", "-c", "rewrite", RUN_BRANCH]);
    commit(&w.root, "sibling.txt", "x\n");
    git(&w.root, &["cherry-pick", BRANCH]);
    commit(&w.root, "late.txt", "changed by a later task\n");
    git(&w.root, &["branch", "-f", RUN_BRANCH, "rewrite"]);
    assert_closes(&mut w, &id);
}

#[test]
fn done_in_a_run_that_lands_nothing_ignores_the_commits() {
    let mut w = World::new(&[StepName::Check], false);
    let (id, path) = w.task(Some("true"), "feature.txt");
    assert!(w.finish(&id).complete);
    commit(&path, "late.txt", "x\n");
    assert_closes(&mut w, &id);
}
