use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::hooks::Host;
use horch_core::roster::Roster;
use horch_core::taskledger::finish::hooks::LedgerHooks;
use horch_core::taskledger::finish::{self, group, CodexSandbox, FinishReport, Tools};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, ReviewMode, StepName};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Task};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{worktree_ops, Store};
use serde_json::{json, Value};

pub(super) const RUN_BRANCH: &str = "fleet/r1";
pub(super) const GROUP: &str = "pair";
const NOTE: &str =
    "## What changes\n\nThe parser reads CSV.\n\n## Why\n\nUsers export CSV.\n\n## Gotchas\n\nnone\n";
pub(super) const CLEAN_TREE: &str = "! grep -rq BROKEN src";
const WORKING_STEPS: [StepName; 7] = [
    StepName::Check,
    StepName::CommentSweep,
    StepName::CodeSweep,
    StepName::ComplexitySweep,
    StepName::Recheck,
    StepName::Land,
    StepName::Cleanup,
];

pub(super) fn sh(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {err}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

pub(super) fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub(super) struct Member {
    pub(super) worker: String,
    pub(super) task: Task,
}

pub(super) struct World {
    pub(super) top: PathBuf,
    pub(super) root: PathBuf,
    pub(super) store: Store,
    pub(super) run: Run,
    pub(super) tools: Tools,
    _dir: tempfile::TempDir,
}

pub(super) fn world(steps: &[StepName]) -> World {
    world_with(steps, None, &[("src/seed.rs", "pub fn seed() {}\n")])
}

pub(super) fn world_with(steps: &[StepName], remote: Option<&str>, seed: &[(&str, &str)]) -> World {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let root = top.join("repo");
    std::fs::create_dir(&root).unwrap();
    sh(&root, &["init", "-q", "-b", "main"]);
    for (key, value) in [("user.name", "t"), ("user.email", "t@example.com")] {
        sh(&root, &["config", key, value]);
    }
    for (file, text) in seed {
        write(&root, file, text);
    }
    sh(&root, &["add", "."]);
    sh(&root, &["commit", "-q", "-m", "init"]);
    sh(&root, &["branch", RUN_BRANCH]);
    if let Some(remote) = remote {
        let bare = top.join("remote.git");
        let bare = bare.to_string_lossy();
        sh(&top, &["init", "-q", "--bare", &bare]);
        sh(&root, &["remote", "add", remote, &bare]);
        sh(&root, &["push", "-q", remote, RUN_BRANCH]);
    }
    let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
    let new = NewRun {
        slug: "r1".into(),
        base_branch: Some("main".into()),
        run_branch: Some(RUN_BRANCH.into()),
        remote: remote.map(Into::into),
        finish_steps: steps.to_vec(),
        ..Default::default()
    };
    let run = store.immediate(|tx| runs::create(tx, &root, &new)).unwrap();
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
    World {
        top,
        root,
        store,
        run,
        tools,
        _dir: dir,
    }
}

pub(super) fn grouped(own: &str, check: &str) -> NewTask {
    let mut task = NewTask::work("feature", "t.md", "dev");
    task.worktree_group = Some(GROUP.into());
    task.own = vec![own.into()];
    task.land_check = Some(check.into());
    task.review_mode = Some(ReviewMode::NoReview);
    task
}

impl World {
    pub(super) fn add(&self, task: &NewTask) -> Task {
        tasks::add(self.store.conn(), &self.run, task, Actor::Orchestrator).unwrap()
    }

    pub(super) fn claim(&mut self) -> Member {
        let new = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let worker = workers::insert(self.store.conn(), &new).unwrap();
        let claimed = self
            .store
            .immediate(|tx| tasks::claim(tx, &worker))
            .unwrap();
        let ClaimOutcome::Claimed(claimed) = claimed else {
            panic!("no startable task for {worker}");
        };
        Member {
            worker,
            task: claimed.task,
        }
    }

    pub(super) fn join(&mut self) -> Member {
        let member = self.claim();
        worktree_ops::create(
            &mut self.store,
            &Git::new("git"),
            &member.worker,
            GROUP,
            None,
            false,
            None,
        )
        .unwrap();
        member
    }

    pub(super) fn pair(&mut self, check: &str) -> (Member, Member) {
        self.add(&grouped("src/a.rs", check));
        self.add(&grouped("src/b.rs", check));
        (self.join(), self.join())
    }

    pub(super) fn shared(&self) -> PathBuf {
        self.root.join(".worktrees/G-pair")
    }

    pub(super) fn commit_by_hand(&self, files: &[(&str, &str)]) -> String {
        let dir = self.shared();
        for (file, text) in files {
            write(&dir, file, text);
            sh(&dir, &["add", "--", file]);
        }
        let mut args = vec!["commit", "-q", "-m", "work", "--"];
        args.extend(files.iter().map(|(file, _)| *file));
        sh(&dir, &args);
        sh(&dir, &["rev-parse", "HEAD"])
    }

    pub(super) fn commit(&self, by: &Member, file: &str, text: &str) -> String {
        let sha = self.commit_by_hand(&[(file, text)]);
        self.store
            .conn()
            .execute(
                "INSERT INTO task_commits VALUES (?1, ?2, ?3, 'now')",
                [&by.task.task_id, &by.worker, &sha],
            )
            .unwrap();
        sha
    }

    pub(super) fn finish(&mut self, member: &Member) -> FinishReport {
        finish::finish(&mut self.store, &self.tools, &member.worker).unwrap()
    }

    fn finish_after_the_comment_sweep(&mut self, member: &Member) -> FinishReport {
        let waiting = self.finish(member);
        assert_eq!(waiting.stopped_at.as_deref(), Some("comment-sweep"));
        for id in &waiting.queued_reviews {
            let sweep = tasks::get(self.store.conn(), id).unwrap();
            tasks::cancel(self.store.conn(), &sweep, "no comment").unwrap();
        }
        self.finish(member)
    }

    pub(super) fn task_named(&self, key: &str) -> Task {
        tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
    }

    pub(super) fn land_group(&mut self) -> anyhow::Result<group::GroupLand> {
        self.land_group_with(&[], "")
    }

    pub(super) fn land_group_with(
        &mut self,
        names: &[&str],
        reason: &str,
    ) -> anyhow::Result<group::GroupLand> {
        let consent = group::WithCancelled {
            names: names.iter().map(|name| name.to_string()).collect(),
            reason: reason.into(),
        };
        let run = &self.run.run_id;
        group::land_group(&mut self.store, &self.tools, run, GROUP, &consent)
    }

    pub(super) fn cancel(&self, member: &Member) {
        let task = self.task(member);
        tasks::cancel(self.store.conn(), &task, "not needed").unwrap();
    }

    pub(super) fn task(&self, member: &Member) -> Task {
        tasks::get(self.store.conn(), &member.task.task_id).unwrap()
    }

    pub(super) fn member_status(&self, member: &Member) -> String {
        self.text(
            "SELECT member_status FROM worktree_group_tasks WHERE task_id = ?1",
            &member.task.task_id,
        )
    }

    pub(super) fn changed_files(&self, member: &Member) -> String {
        self.text(
            "SELECT group_concat(path) FROM task_changed_files WHERE task_id = ?1",
            &member.task.task_id,
        )
    }

    pub(super) fn text(&self, sql: &str, id: &str) -> String {
        self.store
            .conn()
            .query_row(sql, [id], |r| r.get(0))
            .unwrap()
    }

    fn startable(&self) -> Vec<String> {
        tasks::startable(self.store.conn(), &self.run.run_id)
            .unwrap()
            .iter()
            .map(Task::short)
            .collect()
    }

    pub(super) fn on_run_branch(&self) -> Vec<String> {
        let range = format!("main..{RUN_BRANCH}");
        let out = sh(&self.root, &["log", "--name-only", "--format=", &range]);
        let mut files: Vec<String> = out.lines().map(str::to_string).collect();
        files.sort();
        files
    }

    fn worktree_statuses(&self) -> Vec<String> {
        let sql = "SELECT path, status FROM worktrees ORDER BY rowid";
        let mut stmt = self.store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)));
        rows.unwrap()
            .map(|row| {
                let (path, status): (String, String) = row.unwrap();
                let folder = Path::new(&path).file_name().unwrap().to_string_lossy();
                format!("{folder} {status}")
            })
            .collect()
    }

    pub(super) fn registered_worktrees(&self) -> usize {
        sh(&self.root, &["worktree", "list"]).lines().count()
    }
}

pub(super) fn statuses(report: &FinishReport) -> Vec<(&str, &str)> {
    report
        .steps
        .iter()
        .map(|s| (s.name.as_str(), s.status.as_str()))
        .collect()
}

pub(super) fn note<'a>(report: &'a FinishReport, step: &str) -> &'a str {
    let step = report.steps.iter().find(|s| s.name == step).unwrap();
    step.note.as_deref().unwrap_or_default()
}

#[test]
fn a_member_finishes_while_the_file_of_a_sibling_is_broken() {
    let mut w = world(&WORKING_STEPS);
    let (a, b) = w.pair(CLEAN_TREE);
    let mut outside = NewTask::work("next", "n.md", "dev");
    outside.blocked_by = vec!["T-2".into()];
    w.add(&outside);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    write(&w.shared(), "src/a.rs", "BROKEN {\n");

    let report = w.finish_after_the_comment_sweep(&b);

    assert!(report.complete, "{report:?}");
    assert_eq!(statuses(&report)[0], ("check", "passed"));
    assert!(note(&report, "check").contains("src/a.rs"), "{report:?}");
    for step in ["recheck", "land", "cleanup"] {
        assert_eq!(
            note(&report, step),
            "deferred to group close for group pair"
        );
    }
    assert_eq!(statuses(&report)[5], ("land", "not_applicable"));
    assert_eq!(sh(&w.shared(), &["status", "--porcelain"]), "?? src/a.rs");
    assert_eq!(w.registered_worktrees(), 2, "the copy of HEAD is gone");
    assert_eq!(w.member_status(&b), "ready");
    assert_eq!(w.member_status(&a), "active");
    let task = w.task(&b);
    assert_eq!(
        (task.status.as_str(), task.current_worker_id),
        ("landing", None)
    );
    assert_eq!(w.startable(), Vec::<String>::new());
    assert_eq!(w.on_run_branch(), Vec::<String>::new());
}

#[test]
fn a_ready_member_reports_done_and_its_task_waits_for_the_land() {
    let mut w = world(&[StepName::Check, StepName::Land]);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    w.finish(&b);

    assert!(w.finish(&b).complete, "a second finish changes nothing");
    let parked = finish::complete(&mut w.store, &b.worker, "b works", Some("no time"));
    assert!(parked.unwrap_err().to_string().contains("group pair"));
    let done = finish::complete(&mut w.store, &b.worker, "b works", None).unwrap();

    assert_eq!((done.task.as_str(), done.already), ("T-2", false));
    let worker = workers::get(w.store.conn(), &b.worker).unwrap();
    assert_eq!(worker.status, "done");
    let task = w.task(&b);
    assert_eq!(task.status, "landing");
    assert_eq!(task.summary.as_deref(), Some("b works"));
}

#[test]
fn the_last_member_lands_the_group_once_and_ends_every_task() {
    let mut w = world(&WORKING_STEPS);
    let (a, b) = w.pair(CLEAN_TREE);
    let mut outside = NewTask::work("next", "n.md", "dev");
    outside.blocked_by = vec!["T-2".into()];
    w.add(&outside);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    write(&w.shared(), "src/a.rs", "BROKEN {\n");
    assert!(w.finish_after_the_comment_sweep(&b).complete);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    sh(&w.root, &["switch", "-q", RUN_BRANCH]);
    sh(
        &w.root,
        &["commit", "-q", "--allow-empty", "-m", "another task"],
    );
    sh(&w.root, &["switch", "-q", "main"]);

    let report = w.finish_after_the_comment_sweep(&a);

    assert!(report.complete, "{report:?}");
    assert_eq!(statuses(&report)[4], ("recheck", "passed"));
    assert_eq!(statuses(&report)[5], ("land", "passed"));
    assert_eq!(statuses(&report)[6], ("cleanup", "passed"));
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert_eq!(w.changed_files(&a), "src/a.rs");
    assert_eq!(w.changed_files(&b), "src/b.rs");
    assert!(!w.shared().exists());
    assert_eq!(sh(&w.root, &["branch", "--list", "fleet/r1-G-pair"]), "");
    for member in [&a, &b] {
        let task = w.task(member);
        assert_eq!(task.status, "done");
        assert_eq!(task.current_worker_id.as_deref(), Some(&*member.worker));
        assert_eq!(w.member_status(member), "landed");
    }
    assert_eq!(w.startable(), ["T-3"]);
    let done = finish::complete(&mut w.store, &a.worker, "a works", None).unwrap();
    assert_eq!(done.task, "T-1");
    assert_eq!(w.task(&a).summary.as_deref(), Some("a works"));
}

#[test]
fn the_group_recheck_runs_the_check_of_every_member() {
    let mut w = world(&[StepName::Recheck, StepName::Land]);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&grouped("src/b.rs", "test ! -e src/a.rs"));
    let (a, b) = (w.join(), w.join());
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");

    let report = w.finish(&a);

    assert_eq!(report.stopped_at.as_deref(), Some("recheck"), "{report:?}");
    assert_eq!(w.on_run_branch(), Vec::<String>::new());
    assert_eq!(w.task(&b).status, "landing");
    let task = w.task(&a);
    assert_eq!(task.current_worker_id.as_deref(), Some(&*a.worker));
}

#[test]
fn a_cancelled_last_member_does_not_strand_the_ready_ones() {
    let mut w = world(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    let early = w.land_group().unwrap_err().to_string();
    assert!(early.contains("T-1 (running)"), "{early}");
    w.cancel(&a);

    let landed = w.land_group().unwrap();

    assert_eq!(landed.members, ["T-2"]);
    let tip = sh(&w.root, &["rev-parse", RUN_BRANCH]);
    assert_eq!(landed.landed_commit.as_deref(), Some(tip.as_str()));
    assert_eq!(w.on_run_branch(), ["src/b.rs"]);
    assert!(!w.shared().exists());
    assert_eq!(w.task(&b).status, "done");
    assert_eq!(w.member_status(&b), "landed");
    assert_eq!(w.member_status(&a), "cancelled");
}

fn land_without_the_first_member(w: &mut World) -> Member {
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    w.cancel(&a);
    w.land_group().unwrap();
    a
}

fn requeue_and_join(w: &mut World, member: &Member) -> Member {
    let task = w.task(member);
    tasks::requeue_by_operator(w.store.conn(), &task, "the group is closed").unwrap();
    w.join()
}

#[test]
fn a_task_requeued_after_the_close_of_its_group_lands_from_a_new_shared_worktree() {
    let mut w = world(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    let a = land_without_the_first_member(&mut w);

    let again = requeue_and_join(&mut w, &a);
    let second = w.root.join(".worktrees/G-pair-2");
    write(&second, "src/a.rs", "pub fn a() {}\n");
    sh(&second, &["add", "--", "src/a.rs"]);
    sh(&second, &["commit", "-q", "-m", "work"]);

    assert!(w.finish(&again).complete);
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert_eq!(w.task(&again).status, "done");
    assert_eq!(
        w.worktree_statuses(),
        ["G-pair cleaned", "G-pair-2 cleaned"]
    );
}

#[test]
fn a_landed_group_worktree_without_cleanup_does_not_block_a_requeued_task() {
    for is_removed_by_hand in [true, false] {
        let mut w = world(&[StepName::Check, StepName::Land]);
        let a = land_without_the_first_member(&mut w);
        if is_removed_by_hand {
            sh(&w.root, &["worktree", "remove", ".worktrees/G-pair"]);
            sh(&w.root, &["branch", "-D", "fleet/r1-G-pair"]);
        }

        requeue_and_join(&mut w, &a);

        assert!(w.root.join(".worktrees/G-pair-2/src/b.rs").is_file());
        assert_eq!(w.worktree_statuses(), ["G-pair landed", "G-pair-2 open"]);
    }
}

#[test]
fn a_group_land_conflict_lands_nothing_and_is_recorded_once() {
    let mut w = world(&[StepName::Check, StepName::Land]);
    let (a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    w.cancel(&a);
    sh(&w.root, &["switch", "-q", RUN_BRANCH]);
    write(&w.root, "src/b.rs", "pub fn other() {}\n");
    sh(&w.root, &["add", "src/b.rs"]);
    sh(&w.root, &["commit", "-q", "-m", "other"]);
    let tip = sh(&w.root, &["rev-parse", "HEAD"]);

    let why = w.land_group().unwrap_err();

    let stopped = why.downcast_ref::<group::GroupStopped>().unwrap();
    assert_eq!(stopped.step, "land");
    assert_eq!(sh(&w.root, &["rev-parse", RUN_BRANCH]), tip);
    assert_eq!(
        w.text(
            "SELECT group_concat(files_json) FROM task_conflicts WHERE task_id = ?1",
            &b.task.task_id
        ),
        "[\"src/b.rs\"]"
    );
    assert_eq!(w.task(&b).status, "landing");
}

#[test]
fn a_commit_outside_own_fails_the_check_and_names_the_commit_and_the_path() {
    let mut w = world(&[StepName::Check]);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let bypass = w.commit_by_hand(&[("src/b.rs", "pub fn b2() {}\n"), ("src/seed.rs", "\n")]);

    let report = w.finish(&b);

    assert_eq!(report.stopped_at.as_deref(), Some("check"));
    let why = note(&report, "check");
    assert!(
        why.contains(&bypass) && why.contains("src/seed.rs"),
        "{why}"
    );
    assert_eq!(w.member_status(&b), "active");
}

#[test]
fn an_uncommitted_own_file_fails_the_check_and_a_dirty_sibling_file_does_not() {
    let mut w = world(&[StepName::Check]);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    write(&w.shared(), "src/a.rs", "half\n");
    write(&w.shared(), "src/b.rs", "half\n");

    let report = w.finish(&b);

    assert_eq!(report.stopped_at.as_deref(), Some("check"));
    let why = note(&report, "check");
    assert!(
        why.contains("src/b.rs") && !why.contains("src/a.rs"),
        "{why}"
    );
    write(&w.shared(), "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
}

#[test]
fn a_member_with_a_passed_check_does_not_leave_an_uncommitted_file_behind() {
    let mut w = world(&[StepName::Check, StepName::CommentSweep]);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let queued = w.finish(&b).queued_reviews;
    let sweep = tasks::get(w.store.conn(), &queued[0]).unwrap();
    tasks::cancel(w.store.conn(), &sweep, "read").unwrap();
    write(&w.shared(), "src/b.rs", "half\n");

    let refused = finish::finish(&mut w.store, &w.tools, &b.worker).unwrap_err();

    assert!(refused.to_string().contains("src/b.rs"), "{refused}");
    assert_eq!(w.member_status(&b), "active");
}

#[test]
fn a_red_check_names_the_sibling_commit_that_causes_it() {
    let mut w = world(&[StepName::Check]);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let cause = w.commit(&a, "src/a.rs", "BROKEN {\n");

    let report = w.finish(&b);

    let why = note(&report, "check");
    let blame = format!("T-2 passes on base; failure comes from sibling commit {cause} (T-1)");
    assert!(why.contains(&blame), "{why}");
    assert_eq!(w.registered_worktrees(), 2);
}

#[test]
fn a_red_check_of_the_member_itself_blames_no_sibling() {
    let mut w = world(&[StepName::Check]);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    w.commit(&b, "src/b.rs", "BROKEN {\n");

    let report = w.finish(&b);

    assert_eq!(report.stopped_at.as_deref(), Some("check"));
    assert!(!note(&report, "check").contains("sibling"), "{report:?}");
}

fn review_prompts(top: &Path) -> PathBuf {
    let dir = top.join("code-sweep");
    for (_, name, _) in finish::codesweep::REVIEWERS {
        write(&dir, &format!("reviewers/{name}.md"), "Review.\n");
    }
    dir
}

#[test]
fn the_sweeps_of_a_member_show_only_its_own_commits() {
    let mut w = world(&[StepName::CommentSweep, StepName::CodeSweep]);
    w.tools.code_sweep_dir = Some(review_prompts(&w.top));
    w.add(&grouped("src/a.rs", "true"));
    let mut reviewed = grouped("src/b.rs", "true");
    reviewed.review_mode = Some(ReviewMode::Light);
    w.add(&reviewed);
    let (a, b) = (w.join(), w.join());
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    w.commit(&a, "src/a.rs", "pub fn a2() {}\n");

    let mut diffs = Vec::new();
    for sweep in ["comment-sweep", "code-sweep"] {
        let report = w.finish(&b);
        assert_eq!(report.stopped_at.as_deref(), Some(sweep), "{report:?}");
        for id in &report.queued_reviews {
            let review = tasks::get(w.store.conn(), id).unwrap();
            let ticket = PathBuf::from(review.task_file.clone().unwrap());
            diffs.push(std::fs::read_to_string(ticket.with_file_name("diff.patch")).unwrap());
            tasks::cancel(w.store.conn(), &review, "read").unwrap();
        }
    }

    assert!(diffs.len() >= 2, "{diffs:?}");
    for diff in diffs {
        assert!(diff.contains("+pub fn b()"), "{diff}");
        assert!(!diff.contains("src/a.rs"), "{diff}");
    }
}

#[test]
fn a_commit_of_a_sibling_does_not_queue_a_second_sweep() {
    let mut w = world(&[StepName::CommentSweep, StepName::Check]);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let queued = w.finish(&b).queued_reviews;
    let sweep = tasks::get(w.store.conn(), &queued[0]).unwrap();
    tasks::cancel(w.store.conn(), &sweep, "read").unwrap();
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");

    let report = w.finish(&b);

    assert!(report.complete, "{report:?}");
}

const CRATE: [(&str, &str); 4] = [
    (
        "Cargo.toml",
        "[package]\nname = \"pair\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n",
    ),
    (".gitignore", "target\nCargo.lock\n"),
    ("src/lib.rs", "pub mod a;\npub mod b;\n"),
    ("src/a.rs", "pub fn a() {}\n"),
];

#[test]
fn the_complexity_sweep_of_a_member_ignores_a_sibling_file_that_does_not_compile() {
    let mut seed = CRATE.to_vec();
    seed.push(("src/b.rs", "pub fn b() {}\n"));
    let mut w = world_with(&[StepName::ComplexitySweep], None, &seed);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() -> u32 {\n    1\n}\n");
    write(&w.shared(), "src/a.rs", "pub fn a( {\n");

    let report = w.finish(&b);

    assert!(report.complete, "{report:?}");
    assert_eq!(note(&report, "complexity-sweep"), "1 files analysed");
}

const FAKE_GH: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$1 $2" >> "$here/gh.calls"
case "$2" in
create)
  while [ $# -gt 0 ]; do
    if [ "$1" = --body-file ]; then cp "$2" "$here/body.md"; fi
    shift
  done
  echo https://github.com/o/r/pull/7 ;;
view)
  head=$(git rev-parse fleet/r1)
  printf '{"body":"%s","headRefOid":"%s"}' "$(sed 's/$/\\n/' "$here/body.md" | tr -d '\n')" "$head" ;;
edit) cp "$5" "$here/body.md" ;;
esac
"#;

fn install_fake_gh(w: &World) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(&w.tools.gh, FAKE_GH).unwrap();
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&w.tools.gh, mode).unwrap();
}

#[test]
fn a_group_updates_the_pull_request_once_with_a_section_for_each_member() {
    let steps = [StepName::Check, StepName::Land, StepName::Pr];
    let seed = [("src/seed.rs", "pub fn seed() {}\n")];
    let mut w = world_with(&steps, Some("origin"), &seed);
    install_fake_gh(&w);
    let (a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    let unnoted = w.finish(&b);
    assert_eq!(unnoted.stopped_at.as_deref(), Some("pr"), "{unnoted:?}");
    assert_eq!(w.member_status(&b), "active");
    let evidence = w.tools.evidence_root.clone();
    for member in [&a, &b] {
        finish::prnote::set_note(&w.store, &evidence, &member.worker, NOTE).unwrap();
    }
    assert!(w.finish(&b).complete);

    let report = w.finish(&a);

    assert!(report.complete, "{report:?}");
    let body = std::fs::read_to_string(w.top.join("body.md")).unwrap();
    for short in ["T-1", "T-2"] {
        let marker = format!("<!-- horch:task {short} -->");
        assert_eq!(body.matches(&marker).count(), 1, "{body}");
    }
    let calls = std::fs::read_to_string(w.top.join("gh.calls")).unwrap();
    assert!(calls.matches("pr edit").count() <= 1, "{calls}");
    assert_eq!(calls.matches("pr create").count(), 1, "{calls}");
}

fn with_hooks(mut w: World, hooks: Value) -> World {
    let home = w.top.join("home");
    let mut roster = Roster::load_layered(Some(&home), None, None).unwrap();
    let mut dev = roster.require("opus").unwrap().clone();
    dev.name = "dev".into();
    dev.hooks = serde_json::from_value(hooks).unwrap();
    crate::common::insert_user_teammate(&mut roster, &home, dev);
    w.tools.hooks = Some(LedgerHooks {
        host: Host {
            data_root: w.top.join("data"),
            state_root: w.top.join("state"),
            config_root: w.top.join("config"),
            ledger: w.top.join("ledger.sqlite3"),
            workdir: w.root.clone(),
            codex: "codex".into(),
            git: "git".into(),
            rustfmt: "rustfmt".into(),
            pane_check: None,
        },
        roster,
    });
    w
}

#[test]
fn the_hooks_run_for_each_member_and_post_finish_only_for_the_one_that_closes_the_group() {
    let note = |event: &str| json!([{"id": "note", "run": ["/bin/echo", event]}]);
    let hooks = json!({
        "pre_finish": note("before"),
        "post_check": note("checked"),
        "post_finish": note("landed"),
    });
    let mut w = with_hooks(world(&[StepName::Check, StepName::Land]), hooks);
    let (a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert_eq!(
        w.finish(&b).hooks,
        ["hook note: before", "hook note: checked"]
    );
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    let closed = w.finish(&a);
    assert!(closed.complete, "{closed:?}");
    assert_eq!(
        closed.hooks,
        [
            "hook note: before",
            "hook note: checked",
            "hook note: landed"
        ]
    );
}

#[test]
fn a_member_is_not_blocked_by_an_unformatted_file_of_a_sibling() {
    let hooks = json!({"pre_finish": [{"use": "rust-format"}]});
    let mut w = with_hooks(world(&[StepName::Check, StepName::Land]), hooks);
    let (a, b) = w.pair("true");
    w.commit(&a, "src/a.rs", "pub fn  a( ){}\n");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    let blocked = w.finish(&a);
    assert_eq!(blocked.stopped_at.as_deref(), Some("hook rust-format"));
}

#[test]
fn the_close_of_a_group_does_not_repeat_the_check_of_its_last_member() {
    let mut w = world(&[StepName::Check, StepName::Recheck, StepName::Land]);
    let runs = w.top.join("runs");
    let (a, b) = w.pair(&format!("echo run >> '{}'", runs.display()));
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&a).complete);
    let count = || std::fs::read_to_string(&runs).unwrap().lines().count();
    assert_eq!(count(), 1);

    let r = w.finish(&b);

    assert!(r.complete, "{r:?}");
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert_eq!(count(), 2, "1 run for each finish");
}
