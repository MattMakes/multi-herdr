use std::process::Command;

use super::*;
use crate::messaging::broker;
use crate::taskledger::finish::{self, CodexSandbox, FinishReport, Tools};
use crate::taskledger::model::{Actor, StepName, WorkKind};
use crate::taskledger::runs::{self, NewRun, Run};
use crate::taskledger::tasks::{self, NewTask};
use crate::taskledger::workers::{self, NewWorker};

pub(crate) const RUN_BRANCH: &str = "fleet/r1";

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn commit(dir: &Path, file: &str) -> String {
    std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
    git(dir, &["rev-parse", "HEAD"])
}

pub(crate) struct World {
    pub(crate) _tmp: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) store: Store,
    pub(crate) run: Run,
    pub(crate) tools: Tools,
    pub(crate) worker: String,
    pub(crate) wt: PathBuf,
}

impl World {
    pub(crate) fn new(check: &str) -> World {
        World::shaped(|t| t.land_check = Some(check.into()))
    }

    pub(crate) fn shaped(shape: impl FnOnce(&mut NewTask)) -> World {
        let w = World::without_commit(shape);
        commit(&w.wt, "feature.txt");
        w
    }

    pub(crate) fn without_commit(shape: impl FnOnce(&mut NewTask)) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet", "-b", "main"]);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&root, &["config", k, v]);
        }
        commit(&root, "README.md");
        git(&root, &["branch", RUN_BRANCH]);
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some(RUN_BRANCH.into()),
                        finish_steps: vec![StepName::Land],
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let tools = Tools {
            git: Git::new("git"),
            gh: top.join("gh"),
            node: "/bin/sh".into(),
            complexity_cli: None,
            gdcomplexity_cli: None,
            code_sweep_dir: None,
            evidence_root: top.join("evidence"),
            shell: "/bin/sh".into(),
            reviewers_down: Vec::new(),
            codex: CodexSandbox::default(),
            broker: None,
            hooks: None,
        };
        let mut t = NewTask::work("feature", "t.md", "opus");
        shape(&mut t);
        let worker = store
            .immediate(|tx| {
                tasks::add(tx, &run, &t, Actor::Orchestrator)?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "opus".into(),
                        role: Some("opus-1".into()),
                        ..Default::default()
                    },
                )?;
                workers::supervisor_started(tx, &id, 4242, Some(1))?;
                workers::agent_started(tx, &id, 4243, Some(2))?;
                tasks::claim(tx, &id)?;
                Ok(id)
            })
            .unwrap();
        let row = finish::worktree_new_in(&mut store, &tools.git, &worker, "feat", None).unwrap();
        let wt = PathBuf::from(&row.path);
        World {
            _tmp: tmp,
            root,
            store,
            run,
            tools,
            worker,
            wt,
        }
    }

    pub(crate) fn move_run_branch(&self) -> String {
        let tree = format!("{RUN_BRANCH}^{{tree}}");
        let c = git(
            &self.root,
            &["commit-tree", "-p", RUN_BRANCH, "-m", "moved", &tree],
        );
        git(
            &self.root,
            &["update-ref", &format!("refs/heads/{RUN_BRANCH}"), &c],
        );
        c
    }

    pub(crate) fn finish(&mut self) -> FinishReport {
        finish::finish(&mut self.store, &self.tools, &self.worker).unwrap()
    }

    pub(crate) fn head(&self) -> String {
        git(&self.wt, &["rev-parse", "HEAD"])
    }

    pub(crate) fn task_id(&self) -> String {
        workers::get(self.store.conn(), &self.worker)
            .unwrap()
            .task_id
            .unwrap()
    }

    pub(crate) fn row(&self) -> WorktreeRow {
        finish::worktree_of(self.store.conn(), &self.task_id())
            .unwrap()
            .unwrap()
    }

    pub(crate) fn remove_feature_commit(&self) {
        let base = self.row().base_commit.unwrap();
        git(&self.wt, &["reset", "--hard", "--quiet", &base]);
    }

    pub(crate) fn set_steps(&self, steps: &[StepName]) {
        let words: Vec<&str> = steps.iter().map(|s| s.as_str()).collect();
        self.store
            .conn()
            .execute(
                "UPDATE runs SET finish_steps = ?2 WHERE run_id = ?1",
                params![self.run.run_id, serde_json::to_string(&words).unwrap()],
            )
            .unwrap();
    }

    fn remote(&self, reject: bool) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;

        let remote = self._tmp.path().join("remote.git");
        let marker = self._tmp.path().join("push-attempted");
        std::fs::create_dir_all(&remote).unwrap();
        git(&remote, &["init", "--quiet", "--bare"]);
        git(
            &self.root,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        self.store
            .conn()
            .execute(
                "UPDATE runs SET remote = 'origin' WHERE run_id = ?1",
                [&self.run.run_id],
            )
            .unwrap();
        if reject {
            let hook = remote.join("hooks/pre-receive");
            std::fs::write(
                &hook,
                format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
            )
            .unwrap();
            let mut permissions = std::fs::metadata(&hook).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(hook, permissions).unwrap();
        }
        (remote, marker)
    }
}

pub(crate) fn land_note(r: &FinishReport) -> (String, String) {
    let s = r.steps.iter().find(|s| s.name == "land").unwrap();
    (
        s.verdict.clone().unwrap_or_default(),
        s.note.clone().unwrap_or_default(),
    )
}

fn reported_fix(w: &mut World) -> Task {
    let mut fix = NewTask::work("parser panics", "t.md", "debugger");
    fix.parent_task_id = Some(w.task_id());
    let run = &w.run;
    w.store
        .immediate(|tx| tasks::add(tx, run, &fix, Actor::Worker))
        .unwrap()
}

fn block(w: &World, task_id: &str, fix: &Task) {
    w.store
        .conn()
        .execute(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            [task_id, &fix.task_id],
        )
        .unwrap();
}

fn end(w: &World, task: &Task, status: &str) {
    w.store
        .conn()
        .execute(
            "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
            [task.task_id.as_str(), status],
        )
        .unwrap();
}

fn open_waits(w: &World) -> usize {
    workers::waiting(w.store.conn(), &w.worker).unwrap().len()
}

#[test]
fn a_landing_waits_for_the_fix_that_blocks_it_and_for_no_other() {
    for ended in ["done", "cancelled"] {
        let mut w = World::new("true");
        let fix = reported_fix(&mut w);
        block(&w, &w.task_id(), &fix);
        let before = git(&w.root, &["rev-parse", RUN_BRANCH]);

        let r = w.finish();

        assert!(!r.complete, "{r:?}");
        assert!(r.message.contains(&fix.short()), "{}", r.message);
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), before);
        assert_eq!(open_waits(&w), 1, "the watchdog sees why the worker waits");

        end(&w, &fix, ended);
        assert_eq!(open_waits(&w), 0, "{ended}");
        let r = w.finish();
        assert!(r.complete, "{ended}: {r:?}");
    }
}

#[test]
fn a_reported_error_does_not_block_the_landing_by_default() {
    let mut w = World::new("true");
    reported_fix(&mut w);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
}

#[test]
fn a_group_close_waits_for_the_fix_that_blocks_1_member() {
    let mut w = World::new("true");
    let fix = reported_fix(&mut w);
    let run = &w.run;
    let member = NewTask::work("sibling", "s.md", "opus");
    let member = w
        .store
        .immediate(|tx| tasks::add(tx, run, &member, Actor::Orchestrator))
        .unwrap();
    block(&w, &member.task_id, &fix);
    let (worker, task) = finish::held_task(w.store.conn(), &w.worker).unwrap();
    let closing = |task: &Task| super::super::group::ClosingMember {
        task: task.clone(),
        worker_id: w.worker.clone(),
        files: Vec::new(),
    };
    let cx = Ctx {
        tools: &w.tools,
        run: &w.run,
        task: &task,
        worker: &worker,
        worktree: Some(w.row()),
        dir: w.wt.clone(),
        root: w.root.clone(),
        evidence_dir: w.tools.evidence_root.clone(),
        seq: 1,
        default_check: None,
        part: Part::Close(vec![closing(&task), closing(&member)]),
        passed_check: &Default::default(),
    };
    let stopped = waits_for_fix(&w.store, &cx).unwrap().unwrap();
    assert!(stopped.note.contains(&fix.short()), "{}", stopped.note);
    end(&w, &fix, "done");
    assert!(waits_for_fix(&w.store, &cx).unwrap().is_none());
}

#[test]
fn a_clean_zero_commit_task_skips_push_and_pr_then_cleans_up_and_finishes() {
    let mut w = World::shaped(|_| {});
    w.remove_feature_commit();
    w.set_steps(&[StepName::Land, StepName::Pr, StepName::Cleanup]);
    let row = w.row();
    let (_, push_attempted) = w.remote(true);

    let r = w.finish();
    assert!(r.complete, "{r:?}");
    for name in ["land", "pr"] {
        let step = r.steps.iter().find(|s| s.name == name).unwrap();
        assert_eq!(step.status, "not_applicable", "{step:?}");
        assert_eq!(step.note.as_deref(), Some("no commits"), "{step:?}");
    }
    assert_eq!(
        r.steps.iter().find(|s| s.name == "cleanup").unwrap().status,
        "passed"
    );
    assert!(
        !push_attempted.exists(),
        "no push reached the rejecting hook"
    );
    assert!(!w.wt.exists(), "cleanup removed the worktree");
    assert_eq!(
        finish::worktree(w.store.conn(), &row.worktree_id)
            .unwrap()
            .status,
        "cleaned"
    );
    assert!(!w.tools.git.branch_exists(&w.root, &row.branch));

    let done = finish::complete(&mut w.store, &w.worker, "no changes required", None).unwrap();
    assert!(!done.unlanded);
    assert_eq!(
        tasks::get(w.store.conn(), &w.task_id()).unwrap().status,
        "done"
    );
    assert_eq!(
        tasks::requeue(w.store.conn(), &w.task_id(), "worker ended").unwrap(),
        tasks::Requeue::Skipped,
        "a completed zero-commit task never re-queues"
    );
}

fn finish_while_another_task_lands(w: &mut World) -> FinishReport {
    let held =
        finish::locks::repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 (PID 1)").unwrap();
    let (finished, wait_for_finish) = std::sync::mpsc::channel::<()>();
    let other_task = std::thread::spawn(move || {
        let _ = wait_for_finish.recv_timeout(std::time::Duration::from_secs(5));
        drop(held);
    });
    let r = w.finish();
    drop(finished);
    other_task.join().unwrap();
    r
}

fn assert_nothing_to_land(r: &FinishReport) {
    let land = r.steps.iter().find(|s| s.name == "land").unwrap();
    assert_eq!(land.status, "not_applicable", "{land:?}");
    assert_eq!(land.note.as_deref(), Some("no commits"), "{land:?}");
}

fn assert_lands(w: &mut World) {
    let head = w.head();
    let r = w.finish();
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, head, "{note}");
    assert_eq!(w.row().landed_commit, Some(head));
}

#[test]
fn a_worktree_that_only_moved_forward_finishes_while_another_task_lands() {
    for forward in [
        ["merge", "--quiet", RUN_BRANCH].as_slice(),
        &["merge", "--quiet", "-m", "newer run branch", RUN_BRANCH],
        &["pull", "--quiet", "--ff-only", ".", RUN_BRANCH],
        &["rebase", "--quiet", RUN_BRANCH],
    ] {
        let mut w = World::without_commit(|t| t.land_check = Some("true".into()));
        w.set_steps(&[StepName::Land, StepName::Pr, StepName::Cleanup]);
        for _ in 0..2 {
            w.move_run_branch();
            git(&w.wt, forward);
        }
        w.move_run_branch();

        let r = finish_while_another_task_lands(&mut w);

        assert_nothing_to_land(&r);
        assert!(r.complete, "{forward:?}: {r:?}");
        assert!(!w.wt.exists(), "cleanup removed the worktree");
    }
}

#[test]
fn a_task_whose_commit_was_reset_away_still_lands() {
    let mut w = World::new("true");
    w.move_run_branch();
    git(&w.wt, &["reset", "--hard", "--quiet", RUN_BRANCH]);

    assert_lands(&mut w);
}

#[test]
fn a_task_whose_commit_is_on_the_run_branch_but_not_recorded_still_lands() {
    let mut w = World::new("true");
    let head = w.head();
    let (remote, _) = w.remote(false);
    let run_ref = format!("refs/heads/{RUN_BRANCH}");
    git(&w.root, &["update-ref", &run_ref, &head]);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(w.row().landed_commit, Some(head.clone()));
    assert_eq!(git(&remote, &["rev-parse", RUN_BRANCH]), head);
}

#[test]
fn a_landed_task_that_moves_forward_keeps_its_landed_commit() {
    let mut w = World::new("true");
    let landed = w.head();
    assert!(w.finish().complete);
    w.move_run_branch();
    git(&w.wt, &["merge", "--quiet", RUN_BRANCH]);

    let r = w.finish();

    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, landed, "{note}");
    assert_eq!(w.row().landed_commit, Some(landed));
}

#[test]
fn a_moved_forward_worktree_with_uncommitted_files_still_fails_land() {
    let mut w = World::without_commit(|t| t.land_check = Some("true".into()));
    w.move_run_branch();
    git(&w.wt, &["merge", "--quiet", RUN_BRANCH]);
    std::fs::write(w.wt.join("dirty.txt"), "dirty\n").unwrap();

    let r = w.finish();

    assert!(!r.complete, "{r:?}");
    let (_, note) = land_note(&r);
    assert!(note.contains("has uncommitted changes"), "{note}");
}

#[test]
fn a_commit_outside_the_run_branch_is_work_to_land_also_after_a_fast_forward() {
    let mut w = World::without_commit(|t| t.land_check = Some("true".into()));
    git(&w.root, &["switch", "--quiet", "-c", "other", RUN_BRANCH]);
    let other = commit(&w.root, "other.txt");
    git(&w.wt, &["merge", "--quiet", "other"]);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), other);
}

#[test]
fn a_branch_with_a_shortened_reflog_still_lands() {
    let mut w = World::without_commit(|t| t.land_check = Some("true".into()));
    w.move_run_branch();
    git(&w.wt, &["merge", "--quiet", RUN_BRANCH]);
    let branch = format!("refs/heads/{}", w.row().branch);
    git(&w.root, &["reflog", "delete", &format!("{branch}@{{1}}")]);

    assert_lands(&mut w);
}

#[test]
fn a_task_with_one_commit_still_lands_and_pushes() {
    let mut w = World::new("true");
    let head = w.head();
    let (remote, _) = w.remote(false);

    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
    assert_eq!(git(&remote, &["rev-parse", RUN_BRANCH]), head);
}

#[test]
fn a_dirty_zero_commit_worktree_still_fails_land_and_parks() {
    let mut w = World::new("true");
    w.remove_feature_commit();
    std::fs::write(w.wt.join("dirty.txt"), "dirty\n").unwrap();

    let r = w.finish();
    assert!(!r.complete, "{r:?}");
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "error");
    assert!(note.contains("has uncommitted changes"), "{note}");
    let done = finish::complete(
        &mut w.store,
        &w.worker,
        "dirty worktree kept",
        Some("uncommitted work"),
    )
    .unwrap();
    assert!(done.unlanded);
    assert!(tasks::get(w.store.conn(), &w.task_id())
        .unwrap()
        .is_parked());
    assert_eq!(w.row().status, "unlanded");
}

#[test]
fn trf_05_a_red_check_after_a_rebase_resets_the_branch_to_its_tip() {
    let mut w = World::new("false");
    let tip = w.head();
    let moved = w.move_run_branch();
    let r = w.finish();
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed");
    assert!(
        note.starts_with("after the rebase: `false` failed"),
        "{note}"
    );
    assert_eq!(w.head(), tip, "the rebased branch is reset to its tip");
    assert_eq!(git(&w.wt, &["status", "--porcelain"]), "");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);
    assert_eq!(w.row().status, "open");
}

#[test]
fn a_land_whose_check_removes_the_git_file_does_not_reset_the_main_checkout() {
    let mut w = World::new("rm .git; false");
    w.move_run_branch();
    commit(&w.root, "operator.txt");
    std::fs::write(w.root.join("README.md"), "open work\n").unwrap();
    std::fs::write(w.root.join("untracked.txt"), "untracked\n").unwrap();
    let head = git(&w.root, &["rev-parse", "HEAD"]);

    let r = w.finish();

    let read = |file: &str| std::fs::read_to_string(w.root.join(file)).unwrap();
    assert_eq!(read("README.md"), "open work\n");
    assert_eq!(read("untracked.txt"), "untracked\n");
    assert_eq!(git(&w.root, &["rev-parse", "HEAD"]), head);
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed");
    assert!(note.contains("has no .git file"), "{note}");
}

#[test]
fn a_rebase_in_a_folder_without_its_git_file_leaves_the_main_checkout_alone() {
    let w = World::new("true");
    let moved = w.move_run_branch();
    commit(&w.root, "operator.txt");
    let head = git(&w.root, &["rev-parse", "HEAD"]);
    std::fs::remove_file(w.wt.join(".git")).unwrap();

    let rebased = rebase_onto(&w.tools.git, &w.wt, &moved);

    assert_eq!(git(&w.root, &["rev-parse", "HEAD"]), head);
    assert!(format!("{:#}", rebased.err().unwrap()).contains("has no .git file"));
}

#[test]
fn trf_05_a_green_land_keeps_the_rebased_branch() {
    let mut w = World::new("true");
    let tip = w.head();
    let moved = w.move_run_branch();
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    let head = w.head();
    assert_ne!(head, tip);
    assert_eq!(git(&w.wt, &["rev-parse", "HEAD~1"]), moved);
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
}

#[cfg(unix)]
fn hard(w: &World) -> Git {
    let env = crate::runtime::MapEnv::default()
        .with("PATH", &std::env::var("PATH").unwrap())
        .with("HOME", "/nonexistent");
    let hooks = w._tmp.path().join("hooks");
    Git::hardened("git", &w.root, &hooks, &env, Default::default()).unwrap()
}

#[cfg(unix)]
fn advance(w: &World, tested: &str) -> Result<String> {
    let advance = Advance {
        store: &w.store,
        git: &hard(w),
        evidence_root: &w.tools.evidence_root,
        wt: &w.row(),
        run_branch: RUN_BRANCH,
        about: About::default(),
    };
    land_advance(&advance, tested, || Ok(()))
}

#[cfg(unix)]
fn advance_refusal(w: &World, tested: &str) -> String {
    let before = git(&w.root, &["rev-parse", RUN_BRANCH]);
    let why = format!("{:#}", advance(w, tested).unwrap_err());
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), before);
    assert_eq!(w.row().status, "open");
    why
}

#[cfg(unix)]
#[test]
fn land_rebase_then_land_advance_move_the_run_branch_to_the_tested_head() {
    let w = World::new("true");
    let moved = w.move_run_branch();

    let rebased = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap();
    let head = w.head();
    assert_eq!(rebased, Rebased::Head(head.clone()));
    assert_eq!(git(&w.wt, &["rev-parse", "HEAD~1"]), moved);
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);

    assert_eq!(advance(&w, &head).unwrap(), head);
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
    let row = w.row();
    assert_eq!(row.status, "landed");
    assert_eq!(row.landed_commit.as_deref(), Some(head.as_str()));
}

#[cfg(unix)]
#[test]
fn land_advance_moves_a_run_branch_that_the_main_checkout_uses() {
    let w = World::new("true");
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    let head = w.head();

    assert_eq!(advance(&w, &head).unwrap(), head);

    assert_eq!(git(&w.root, &["rev-parse", "HEAD"]), head);
    assert!(w.root.join("feature.txt").exists());
}

#[cfg(unix)]
#[test]
fn land_advance_refuses_a_move_that_is_not_a_fast_forward() {
    let w = World::new("true");
    w.move_run_branch();

    let why = advance_refusal(&w, &w.head());

    assert!(why.contains("not a fast-forward"), "{why}");
}

#[cfg(unix)]
#[test]
fn land_advance_refuses_a_commit_that_is_not_the_branch_head() {
    let w = World::new("true");
    let tested = w.head();
    commit(&w.wt, "later.txt");

    let why = advance_refusal(&w, &tested);

    assert!(why.contains("is not the head of"), "{why}");
}

#[cfg(unix)]
#[test]
fn land_advance_and_land_rebase_refuse_a_branch_that_is_not_the_recorded_branch() {
    let w = World::new("true");
    git(&w.wt, &["switch", "--quiet", "-c", "other"]);
    let tested = commit(&w.wt, "other.txt");

    let why = advance_refusal(&w, &tested);
    assert!(why.contains("not its recorded branch"), "{why}");
    let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();
    assert!(why.to_string().contains("not its recorded branch"));
}

#[cfg(unix)]
#[test]
fn land_rebase_refuses_uncommitted_changes() {
    let w = World::new("true");
    std::fs::write(w.wt.join("feature.txt"), "changed\n").unwrap();

    let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();

    assert!(why.to_string().contains("uncommitted changes"), "{why}");
}

#[cfg(unix)]
#[test]
fn land_rebase_stops_on_a_conflict_and_abort_gives_the_old_tip() {
    let w = World::new("true");
    let tip = w.head();
    conflicting_commit(&w);

    let stopped = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap();

    assert_eq!(stopped, Rebased::Conflict(vec!["feature.txt".into()]));
    assert_eq!(rebase_abort(&hard(&w), &w.row()).unwrap(), tip);
    assert_eq!(w.head(), tip);
    assert_eq!(git(&w.wt, &["status", "--porcelain"]), "");
}

#[cfg(unix)]
fn conflicting_commit(w: &World) {
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    std::fs::write(w.root.join("feature.txt"), "other text\n").unwrap();
    git(&w.root, &["add", "feature.txt"]);
    git(&w.root, &["commit", "--quiet", "-m", "other"]);
}

#[cfg(unix)]
#[test]
fn a_landed_worktree_is_not_landed_again() {
    let w = World::new("true");
    let head = w.head();
    advance(&w, &head).unwrap();

    let why = advance(&w, &head).unwrap_err();

    assert!(why.to_string().contains("is landed"), "{why}");
    let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();
    assert!(why.to_string().contains("is landed"), "{why}");
}

fn assert_land_refuses(w: &mut World, branch: &str, unlanded: &str) {
    let before = git(&w.root, &["rev-parse", RUN_BRANCH]);

    let r = w.finish();

    assert_eq!(r.stopped_at.as_deref(), Some("land"), "{r:?}");
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed", "{note}");
    assert!(note.contains(branch), "{note}");
    assert!(note.contains(&unlanded[..12]), "{note}");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), before);
}

#[test]
fn a_removed_worktree_folder_with_an_unlanded_commit_never_passes_land() {
    let mut w = World::new("true");
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    let (branch, unlanded) = (w.row().branch, w.head());
    std::fs::remove_dir_all(&w.wt).unwrap();

    assert_land_refuses(&mut w, &branch, &unlanded);
}

#[test]
fn a_cleaned_worktree_never_passes_land_when_the_run_branch_lost_its_commit() {
    let feature = |t: &mut NewTask| t.land_check = Some("true".into());
    let report = |t: &mut NewTask| {
        t.check_none = true;
        t.work_kind = Some(WorkKind::Report);
    };
    for shape in [feature as fn(&mut NewTask), report] {
        let mut w = World::shaped(shape);
        w.set_steps(&[StepName::Land, StepName::Cleanup]);
        git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
        let before = git(&w.root, &["rev-parse", RUN_BRANCH]);
        let (branch, landed) = (w.row().branch, w.head());
        let r = w.finish();
        assert!(r.complete && !w.wt.exists(), "{r:?}");
        git(&w.root, &["reset", "--hard", "--quiet", &before]);

        assert_land_refuses(&mut w, &branch, &landed);
    }
}

const FEATURE: &str = "feature.txt";

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

fn run_tip(w: &World) -> String {
    git(&w.root, &["rev-parse", RUN_BRANCH])
}

fn assert_not_landed(w: &World, r: &FinishReport, run_tip_before: &str) -> String {
    let (verdict, note) = land_note(r);
    assert_eq!(verdict, "not landed", "{note}");
    assert_eq!(run_tip(w), run_tip_before);
    assert_eq!(w.row().status, "open");
    note
}

fn git_that_first(w: &World, word: &str, script: &str) -> Git {
    let bin = w._tmp.path().join("racing-git");
    let once = w._tmp.path().join("raced");
    let text = format!(
        "#!/bin/sh\ncase \" $* \" in *\" {word} \"*) if [ ! -e '{once}' ]; then \
         touch '{once}'; (cd '{wt}' && {script}) >/dev/null 2>&1; fi ;; esac\nexec git \"$@\"\n",
        once = once.display(),
        wt = w.wt.display(),
    );
    crate::test_support::write_warmed(&bin, &text, &["--version"]);
    Git::new(bin)
}

const COMMIT_LATE: &str = "echo late > late.txt && git add late.txt && git commit --quiet -m late";

#[test]
fn an_edit_made_during_a_red_land_check_stays_in_the_worktree() {
    let mut w = World::new("echo 'open work' > feature.txt; false");
    let moved = w.move_run_branch();

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &moved);
    assert_eq!(read(&w.wt, FEATURE), "open work\n");
    assert!(note.contains("stays on its rebase"), "{note}");
    assert!(note.contains(FEATURE), "{note}");
}

#[test]
fn a_commit_made_during_a_red_land_check_stays_on_the_branch() {
    let mut w = World::new(&format!("{COMMIT_LATE}; false"));
    let moved = w.move_run_branch();

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &moved);
    assert_eq!(git(&w.wt, &["log", "-1", "--format=%s"]), "late");
    assert!(note.contains("stays on its rebase"), "{note}");
}

#[test]
fn a_new_file_made_during_a_red_land_check_stays_and_the_rebase_is_undone() {
    let mut w = World::new("echo new > new.txt; false");
    let tip = w.head();
    let moved = w.move_run_branch();

    let r = w.finish();

    assert_not_landed(&w, &r, &moved);
    assert_eq!(w.head(), tip);
    assert_eq!(git(&w.wt, &["status", "--porcelain"]), "?? new.txt");
}

fn conflicting_free_change_on_the_run_branch(w: &World, file: &str) -> String {
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    std::fs::write(w.root.join(file), "from the run branch\n").unwrap();
    git(&w.root, &["add", file]);
    git(&w.root, &["commit", "--quiet", "-m", "another task"]);
    let tip = git(&w.root, &["rev-parse", "HEAD"]);
    git(&w.root, &["switch", "--quiet", "main"]);
    tip
}

#[test]
fn an_update_that_git_refuses_names_the_error_of_git_and_no_move() {
    let mut w = World::new("true");
    let before = run_tip(&w);
    let lock = format!(".git/refs/heads/{RUN_BRANCH}.lock");
    std::fs::write(w.root.join(lock), "").unwrap();

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &before);
    assert!(note.contains("cannot lock ref"), "{note}");
    assert!(!note.contains("moved during the land"), "{note}");
}

#[cfg(unix)]
#[test]
fn a_run_branch_that_moves_at_the_update_is_reported_as_moved() {
    let mut w = World::new("true");
    let before = run_tip(&w);
    let mv = format!(
        "git update-ref refs/heads/{RUN_BRANCH} \
         $(git commit-tree -p {RUN_BRANCH} -m moved '{RUN_BRANCH}^{{tree}}')"
    );
    w.tools.git = git_that_first(&w, "update-ref", &mv);

    let r = w.finish();

    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed", "{note}");
    assert!(note.contains("moved during the land"), "{note}");
    assert_ne!(run_tip(&w), before);
}

#[test]
fn a_commit_made_while_the_land_undoes_its_rebase_stays_on_the_branch() {
    let mut w = World::new("false");
    let moved = w.move_run_branch();
    w.tools.git = git_that_first(&w, "update-ref", COMMIT_LATE);

    let r = w.finish();

    assert_not_landed(&w, &r, &moved);
    assert_eq!(git(&w.wt, &["log", "-1", "--format=%s"]), "late");
}

#[test]
fn an_edit_made_while_the_land_undoes_its_rebase_stays_in_the_worktree() {
    let mut w = World::new("false");
    let moved = conflicting_free_change_on_the_run_branch(&w, "README.md");
    w.tools.git = git_that_first(&w, "read-tree", "echo 'open work' > README.md");

    let r = w.finish();

    assert_not_landed(&w, &r, &moved);
    assert_eq!(read(&w.wt, "README.md"), "open work\n");
    assert_eq!(git(&w.wt, &["status", "--porcelain"]), "M README.md");
    assert_eq!(git(&w.wt, &["rev-parse", "HEAD~1"]), moved);
}

#[test]
fn an_undone_rebase_leaves_the_files_of_the_tip() {
    let mut w = World::new("false");
    let tip = w.head();
    let moved = conflicting_free_change_on_the_run_branch(&w, "README.md");

    let r = w.finish();

    assert_not_landed(&w, &r, &moved);
    assert_eq!(w.head(), tip);
    assert_eq!(read(&w.wt, "README.md"), "README.md\n");
    assert_eq!(git(&w.wt, &["status", "--porcelain"]), "");
}

#[test]
fn a_commit_made_during_a_green_land_check_does_not_land_until_a_check_saw_it() {
    let mut w = World::new(&format!("test -e late.txt || ({COMMIT_LATE})"));
    let before = run_tip(&w);

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &before);
    assert!(note.contains("the head moved from"), "{note}");
    assert_eq!(git(&w.wt, &["log", "-1", "--format=%s"]), "late");

    assert!(w.finish().complete);
    assert_eq!(run_tip(&w), w.head());
}

#[test]
fn an_uncommitted_edit_that_lets_the_land_check_pass_lands_nothing() {
    for file in [FEATURE, "forgotten.txt"] {
        let mut w = World::new(&format!("echo fixed > {file}; grep -q fixed {file}"));
        let before = run_tip(&w);

        let r = w.finish();

        let note = assert_not_landed(&w, &r, &before);
        assert!(
            note.contains(&format!("changed these files: {file}.")),
            "{note}"
        );
        assert!(note.contains(".gitignore"), "{note}");
        assert_eq!(read(&w.wt, file), "fixed\n");
    }
}

#[test]
fn a_land_note_names_at_most_5_changed_files() {
    let mut w = World::new("touch f1 f2 f3 f4 f5 f6 f7");
    let before = run_tip(&w);

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &before);
    assert!(note.contains("f1, f2, f3, f4, f5 and 2 more."), "{note}");
}

#[test]
fn a_commit_made_while_the_land_waits_for_the_lock_does_not_join_the_next_rebase() {
    let mut w = World::new("true");
    let held =
        finish::locks::repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 (PID 1)").unwrap();
    let evidence = w.tools.evidence_root.join(w.task_id()).join(&w.worker);
    let (root, wt) = (w.root.clone(), w.wt.clone());
    let others = std::thread::spawn(move || {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let log = evidence.join("1-land.log");
        while !std::fs::read_to_string(&log).is_ok_and(|t| t.contains("waiting for the land lock"))
        {
            assert!(std::time::Instant::now() < until, "the land never waited");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        commit(&wt, "late.txt");
        let tree = format!("{RUN_BRANCH}^{{tree}}");
        let moved = git(
            &root,
            &["commit-tree", "-p", RUN_BRANCH, "-m", "moved", &tree],
        );
        let run_ref = format!("refs/heads/{RUN_BRANCH}");
        git(&root, &["update-ref", &run_ref, &moved]);
        drop(held);
        moved
    });

    let r = w.finish();

    let moved = others.join().unwrap();
    assert_not_landed(&w, &r, &moved);
    assert_eq!(git(&w.wt, &["log", "-1", "--format=%s"]), "late.txt");
}

#[cfg(unix)]
#[test]
fn a_commit_and_a_push_in_a_test_repository_start_no_git_maintenance() {
    let w = World::without_commit(|_| {});
    w.remote(false);
    let trace = w._tmp.path().join("trace.json");
    let traced = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(&w.wt)
            .args(args)
            .env("GIT_TRACE2_EVENT", &trace)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };

    traced(&["commit", "--quiet", "--allow-empty", "-m", "traced"]);
    traced(&["push", "--quiet", "origin", "HEAD:refs/heads/traced"]);

    let ran = std::fs::read_to_string(&trace).unwrap();
    assert!(ran.contains("git-receive-pack"), "{ran}");
    let started: Vec<&str> = ran
        .lines()
        .filter(|l| l.contains("child_start") && l.contains(r#""maintenance""#))
        .collect();
    assert!(started.is_empty(), "{started:#?}");
}

#[cfg(unix)]
fn serve_broker(w: &mut World) -> crate::messaging::report::Server {
    let env = crate::runtime::MapEnv::default()
        .with("PATH", &std::env::var("PATH").unwrap())
        .with("HOME", "/nonexistent");
    let top = w._tmp.path().canonicalize().unwrap();
    let executor = broker::LedgerExecutor {
        ledger: top.join("ledger.sqlite3"),
        git: "git".into(),
        evidence_root: w.tools.evidence_root.clone(),
        hooks: top.join("hooks"),
        worktrees: None,
        env: std::sync::Arc::new(env),
    };
    let identity = broker::Identity {
        worker_id: w.worker.clone(),
    };
    let socket = top.join("b.sock");
    w.tools.broker = Some(broker::Broker::Socket(socket.clone()));
    broker::serve(socket, identity, Box::new(executor)).unwrap()
}

#[cfg(unix)]
#[test]
fn a_broker_land_refuses_an_uncommitted_edit_that_lets_the_check_pass() {
    let mut w = World::new("echo fixed > feature.txt; grep -q fixed feature.txt");
    let before = run_tip(&w);
    let _server = serve_broker(&mut w);

    let r = w.finish();

    let note = assert_not_landed(&w, &r, &before);
    assert!(note.contains("changed these files: feature.txt."), "{note}");
    assert_eq!(read(&w.wt, FEATURE), "fixed\n");
}

#[cfg(unix)]
#[test]
fn a_broker_land_does_not_run_a_check_again_that_passed_on_the_same_code() {
    let mut w = World::shaped(|_| {});
    let runs = w._tmp.path().join("runs");
    let check = format!("echo run >> '{}'", runs.display());
    finish::set_default_check(w.store.conn(), &w.run.run_id, &check).unwrap();
    w.set_steps(&[StepName::Check, StepName::Land]);
    let _server = serve_broker(&mut w);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(std::fs::read_to_string(runs).unwrap(), "run\n");
    let (verdict, _) = land_note(&r);
    assert!(verdict.contains("passed on the same code at "), "{verdict}");
    assert_eq!(w.row().status, "landed");
}
