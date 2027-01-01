use std::path::Path;

use horch_core::taskledger::finish::{self, cleanup, land, Ctx, WorktreeRow};
use horch_core::taskledger::model::StepName;
use horch_core::taskledger::{tasks, workers};

use super::{commit, git, note, step, verdict, World, BRANCH, RUN_BRANCH};

fn move_run_branch_script(root: &Path) -> String {
    format!(
        "c=$(git -C {r} commit-tree -p {RUN_BRANCH} -m moved {RUN_BRANCH}^{{tree}}) && git -C {r} update-ref refs/heads/{RUN_BRANCH} $c",
        r = root.display()
    )
}

#[test]
fn a_clean_branch_lands_on_the_run_branch_by_a_ref_update() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "land").status, "passed");
    assert_eq!(verdict(&r, "land"), head);
    assert_eq!(
        note(&r, "land"),
        format!("{BRANCH} landed on {RUN_BRANCH} at {}", &head[..12])
    );
    assert_eq!(w.rev(RUN_BRANCH), head);
    assert_eq!(git(&w.root, &["branch", "--show-current"]), "main");
    let wt = w.worktree();
    assert_eq!(wt.status, "landed");
    assert_eq!(wt.landed_commit.as_deref(), Some(head.as_str()));
    assert_eq!(
        std::fs::read_to_string(w.log(&id, "1-land.log")).unwrap(),
        format!("{}\n", note(&r, "land"))
    );
}

#[test]
fn a_checked_out_run_branch_is_fast_forwarded_by_a_merge() {
    let mut w = World::new(&[StepName::Land], false);
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    let (id, path) = w.task(None, "feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(git(&w.root, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        std::fs::read_to_string(w.root.join("feature.txt")).unwrap(),
        "work\n"
    );
}

#[test]
fn a_branch_with_a_merge_commit_on_the_run_branch_lands_by_fast_forward() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    git(&path, &["switch", "--quiet", "-c", "side", &w.base]);
    commit(&path, "side.txt", "side\n");
    git(&path, &["switch", "--quiet", BRANCH]);
    git(
        &path,
        &["merge", "--quiet", "--no-ff", "-m", "merge side", "side"],
    );
    let head = git(&path, &["rev-parse", "HEAD"]);
    let parents = git(&path, &["rev-list", "--parents", "-n", "1", "HEAD"]);
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(w.rev(RUN_BRANCH), head, "the merge commit lands as it is");
    assert_eq!(
        git(&w.root, &["rev-list", "--parents", "-n", "1", RUN_BRANCH]),
        parents,
        "the merge keeps both parents"
    );
    assert_eq!(w.worktree().landed_commit.as_deref(), Some(head.as_str()));
}

#[test]
fn a_rebase_conflict_lands_nothing_and_aborts_the_rebase() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    let moved = commit(&w.root, "feature.txt", "other\n");
    git(&w.root, &["switch", "--quiet", "main"]);
    let r = w.finish(&id);
    assert!(!r.complete);
    assert_eq!(r.stopped_at.as_deref(), Some("land"));
    assert_eq!(step(&r, "land").status, "failed");
    assert_eq!(verdict(&r, "land"), "not landed");
    let why = format!(
        "rebase on {RUN_BRANCH} conflicts; resolve it with git rebase {RUN_BRANCH} in {}, commit, then run finish again",
        path.display()
    );
    assert_eq!(note(&r, "land"), why);
    assert_eq!(r.message, format!("T-1 land: {why}"));
    assert_eq!(w.rev(RUN_BRANCH), moved, "the run branch is unchanged");
    let wt = w.worktree();
    assert_eq!(wt.status, "open");
    assert_eq!(wt.reason.as_deref(), Some(why.as_str()));
    assert_eq!(
        git(&path, &["status", "--porcelain"]),
        "",
        "no rebase is left"
    );
}

#[test]
fn a_red_check_after_the_rebase_lands_nothing() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, _) = w.task(Some("false"), "feature.txt");
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "land"), "not landed");
    assert_eq!(
        note(&r, "land"),
        format!(
            "after the rebase: `false` failed; read {}",
            w.log(&id, "1-land.log").display()
        )
    );
    assert_eq!(w.rev(RUN_BRANCH), w.base);
    assert_eq!(w.worktree().status, "open");
}

#[test]
fn a_run_branch_that_moves_during_1_check_is_rebased_and_checked_again() {
    let mut w = World::new(&[StepName::Land], false);
    let top = w.top();
    let count = top.join("count");
    let mark = top.join("moved");
    let check = format!(
        "echo x >> {c}; test -f {m} || {{ touch {m}; {mv}; }}",
        c = count.display(),
        m = mark.display(),
        mv = move_run_branch_script(&w.root)
    );
    let (id, path) = w.task(Some(&check), "feature.txt");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(std::fs::read_to_string(&count).unwrap(), "x\nx\n");
    let head = git(&path, &["rev-parse", "HEAD"]);
    assert_eq!(w.rev(RUN_BRANCH), head);
    let moved = git(&path, &["rev-parse", "HEAD~1"]);
    assert_eq!(git(&w.root, &["log", "-1", "--format=%s", &moved]), "moved");
}

#[test]
fn a_run_branch_that_moves_during_every_check_lands_nothing() {
    let mut w = World::new(&[StepName::Land], false);
    let count = w.top().join("count");
    let check = format!(
        "echo x >> {c}; {mv}",
        c = count.display(),
        mv = move_run_branch_script(&w.root)
    );
    let (id, path) = w.task(Some(&check), "feature.txt");
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "land"), "not landed");
    assert_eq!(
        note(&r, "land"),
        format!("{RUN_BRANCH} moved during each of 5 checks; run finish again")
    );
    assert_eq!(std::fs::read_to_string(&count).unwrap().lines().count(), 5);
    assert_ne!(w.rev(RUN_BRANCH), git(&path, &["rev-parse", "HEAD"]));
    assert_eq!(w.worktree().status, "open");
}

#[test]
fn a_land_pushes_and_a_failed_push_is_retried_by_the_next_finish() {
    let mut w = World::new(&[StepName::Land], true);
    let (id, path) = w.task(None, "feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    let remote = w.top().join("remote.git");
    git(
        &w.root,
        &["remote", "set-url", "origin", "/nonexistent/remote.git"],
    );
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "land"), "landed, not pushed");
    assert!(
        note(&r, "land").starts_with(&format!("push of {RUN_BRANCH} to origin failed: ")),
        "{r:?}"
    );
    let wt = w.worktree();
    assert_eq!(wt.status, "landed");
    assert_eq!(wt.landed_commit.as_deref(), Some(head.as_str()));
    assert_eq!(w.rev(RUN_BRANCH), head, "the land stands");

    git(
        &w.root,
        &["remote", "set-url", "origin", &remote.to_string_lossy()],
    );
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(
        note(&r, "land"),
        format!("{RUN_BRANCH} pushed to origin; it holds {head}")
    );
    assert_eq!(git(&remote, &["rev-parse", RUN_BRANCH]), head);
}

#[test]
fn a_land_with_a_remote_names_the_push() {
    let mut w = World::new(&[StepName::Land], true);
    let (id, path) = w.task(None, "feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    let r = w.finish(&id);
    assert_eq!(
        note(&r, "land"),
        format!(
            "{BRANCH} landed on {RUN_BRANCH} at {}; pushed to origin",
            &head[..12]
        )
    );
    let first = note(&r, "land");
    let r = w.finish(&id);
    assert!(r.complete);
    assert_eq!(step(&r, "land").rounds, 1, "a passed land stands");
    assert_eq!(note(&r, "land"), first);
}

#[test]
fn a_task_that_is_not_landing_lands_nothing() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    let worker = workers::get(w.store.conn(), &id).unwrap();
    let task = tasks::get(w.store.conn(), worker.task_id.as_deref().unwrap()).unwrap();
    assert_eq!(task.status, "running");
    let evidence = w.top().join("ev");
    std::fs::create_dir_all(&evidence).unwrap();
    let run = w.run.clone();
    let tools = w.tools.clone();
    let cx = Ctx {
        tools: &tools,
        run: &run,
        task: &task,
        worker: &worker,
        worktree: Some(w.worktree()),
        dir: path,
        root: w.root.clone(),
        evidence_dir: evidence,
        seq: 1,
        default_check: None,
        part: finish::group::Part::Alone,
        passed_check: &Default::default(),
    };
    let o = land::land(&mut w.store, &cx).unwrap();
    assert_eq!(o.verdict.as_deref(), Some("not landed"));
    assert_eq!(o.evidence, None);
    assert_eq!(
        o.note,
        "T-1 is no longer this worker's (running); stop work and end your turn"
    );
    assert_eq!(w.worktree().status, "open");
    assert_eq!(w.rev(RUN_BRANCH), w.base);
}

#[test]
fn unsafe_to_remove_names_the_first_reason_work_could_be_lost() {
    let mut w = World::new(&[StepName::Land], true);
    let (_, path) = w.task(None, "feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    let g = w.tools.git.clone();
    let why = |wt: &WorktreeRow| {
        cleanup::unsafe_to_remove(&g, &w.root, wt, RUN_BRANCH, Some("origin")).unwrap()
    };
    let wt = w.worktree();
    let gone = WorktreeRow {
        path: w.top().join("gone").to_string_lossy().into_owned(),
        ..wt.clone()
    };
    assert_eq!(why(&gone), None, "a missing folder loses nothing");
    std::fs::write(path.join("scratch.txt"), "x\n").unwrap();
    assert_eq!(
        why(&wt).as_deref(),
        Some("1 uncommitted or untracked files, e.g. ?? scratch.txt")
    );
    git(&path, &["stash", "push", "--quiet", "--include-untracked"]);
    let stash = git(&w.root, &["stash", "list"]);
    assert_eq!(why(&wt), Some(format!("a stash names {BRANCH}: {stash}")));
    git(&path, &["stash", "drop", "--quiet"]);
    assert_eq!(
        why(&wt),
        Some(format!("1 commits on {BRANCH} are not on {RUN_BRANCH}"))
    );
    git(
        &w.root,
        &["update-ref", &format!("refs/heads/{RUN_BRANCH}"), &head],
    );
    let landed = WorktreeRow {
        landed_commit: Some(head.clone()),
        ..wt.clone()
    };
    assert_eq!(why(&wt), None, "no landed commit: the remote is not asked");
    assert_eq!(
        why(&landed),
        Some(format!("origin/{RUN_BRANCH} does not have {head} yet"))
    );
    git(&w.root, &["push", "--quiet", "origin", RUN_BRANCH]);
    assert_eq!(why(&landed), None);
}

#[test]
fn a_dirty_worktree_is_kept_by_cleanup() {
    let mut w = World::new(&[StepName::Land, StepName::Cleanup], false);
    let (id, path) = w.task(None, "feature.txt");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert!(!path.exists());
    let mut w = World::new(&[StepName::Land], false);
    let (id, path) = w.task(None, "feature.txt");
    assert!(w.finish(&id).complete);
    std::fs::write(path.join("scratch.txt"), "x\n").unwrap();
    let o = cleanup::remove(&w.store, &w.tools.git, &w.worktree(), RUN_BRANCH, None).unwrap();
    assert_eq!(o.verdict.as_deref(), Some("kept"));
    assert_eq!(
        o.note,
        "the worktree stays: 1 uncommitted or untracked files, e.g. ?? scratch.txt"
    );
    assert!(path.exists());
    assert_eq!(w.worktree().status, "landed");
}

#[test]
fn a_failed_branch_delete_is_retried_by_the_watchdog() {
    let mut w = World::new(&[StepName::Land, StepName::Cleanup], false);
    let (id, path) = w.task(None, "feature.txt");
    let lock = w
        .root
        .join(".git/refs/heads")
        .join(format!("{BRANCH}.lock"));
    std::fs::write(&lock, "").unwrap();
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "cleanup"), "cleanup failed");
    let n = note(&r, "cleanup");
    assert!(n.starts_with("git update-ref -d "), "{n}");
    assert!(n.ends_with("; the watchdog retries it"), "{n}");
    let wt = w.worktree();
    assert_eq!(wt.status, "cleanup_failed");
    assert_eq!(
        wt.reason.as_deref(),
        n.strip_suffix("; the watchdog retries it")
    );
    assert!(!path.exists(), "the folder went before the branch");

    w.store
        .conn()
        .execute(
            "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, origin, created_at)
             VALUES ('orphan', ?1, '/nonexistent/orphan', 'x', 'main', 'cleanup_failed', 'native', '2026-01-01T00:00:00Z')",
            [w.root.to_string_lossy()],
        )
        .unwrap();
    std::fs::remove_file(&lock).unwrap();
    let out = cleanup::retry_cleanup(&mut w.store, &w.tools.git).unwrap();
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].0, path.to_string_lossy());
    assert_eq!(out[0].1.verdict.as_deref(), Some("0 bytes freed"));
    assert_eq!(out[0].1.note, format!("{} is gone", path.display()));
    assert_eq!(w.worktree_by_path(&path), "cleaned");
    assert!(!git(&w.root, &["branch", "--list", BRANCH]).contains(BRANCH));
}

impl World {
    fn worktree_by_path(&self, path: &Path) -> String {
        self.store
            .conn()
            .query_row(
                "SELECT status FROM worktrees WHERE path = ?1",
                [path.to_string_lossy()],
                |r| r.get(0),
            )
            .unwrap()
    }
}
