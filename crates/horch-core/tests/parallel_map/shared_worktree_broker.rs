use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use horch_core::messaging::broker::{self, Identity, LedgerExecutor, Reply, Request};
use horch_core::messaging::report::Server;
use horch_core::runtime::MapEnv;
use horch_core::taskledger::finish::{clean_copy::CopyOf, FinishReport};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::StepName;
use horch_core::taskledger::tasks::{NewTask, Task};
use horch_core::vcs::outside_root::{self, PaneRoots};

use super::shared_worktree_finish::{
    grouped, note, sh, statuses, world, write, Member, World, CLEAN_TREE, RUN_BRANCH,
};
use crate::warm;

const CLOSING_STEPS: [StepName; 4] = [
    StepName::Check,
    StepName::Recheck,
    StepName::Land,
    StepName::Cleanup,
];

const GIT_IN_A_SANDBOX: &str = r#"#!/bin/sh
[ "$1" = warm ] && exit 0
for word in "$@"; do
  case "$word" in
    add|remove|rebase|reset|cherry-pick|commit|update-ref|merge|branch|push)
      echo "Operation not permitted" >&2; exit 1 ;;
  esac
done
exec git "$@"
"#;

const GIT_WITHOUT_WORKTREE_ADD: &str = r#"#!/bin/sh
[ "$1" = warm ] && exit 0
case " $* " in *" worktree add "*) echo "disk full" >&2; exit 1 ;; esac
exec git "$@"
"#;

fn script(w: &World, name: &str, text: &str) -> PathBuf {
    let path = w.top.join(name);
    assert!(warm::write_warmed(&path, text, &["warm"]).status.success());
    path
}

fn sandboxed(steps: &[StepName]) -> World {
    let mut w = world(steps);
    w.tools.git = Git::new(script(&w, "sandboxed-git", GIT_IN_A_SANDBOX));
    w
}

fn serve_with(w: &mut World, member: &Member, git: PathBuf) -> Server {
    let roots = w.top.join("horch-worktrees/0a1b2c3d").into();
    serve_in(w, member, git, roots)
}

fn serve_in(w: &mut World, member: &Member, git: PathBuf, roots: PaneRoots) -> Server {
    let env = MapEnv::default()
        .with("PATH", &std::env::var("PATH").unwrap())
        .with("HOME", "/nonexistent");
    let exec = LedgerExecutor {
        ledger: w.top.join("ledger.sqlite3"),
        git,
        evidence_root: w.tools.evidence_root.clone(),
        hooks: w.top.join("hooks"),
        worktrees: Some(roots),
        env: Arc::new(env),
    };
    let identity = Identity {
        worker_id: member.worker.clone(),
    };
    let socket = w.top.join(format!("{}.sock", member.task.short()));
    w.tools.broker = Some(broker::Broker::Socket(socket.clone()));
    broker::serve(socket, identity, Box::new(exec)).unwrap()
}

fn finish_in_pane(w: &mut World, member: &Member) -> FinishReport {
    let _server = serve_with(w, member, "git".into());
    w.finish(member)
}

fn ask(w: &mut World, member: &Member, request: &Request) -> anyhow::Result<Reply> {
    let server = serve_with(w, member, "git".into());
    broker::send(server.path(), request)
}

fn commit_on_the_run_branch(w: &World, file: &str, text: &str) {
    sh(&w.root, &["switch", "-q", RUN_BRANCH]);
    write(&w.root, file, text);
    sh(&w.root, &["add", file]);
    sh(&w.root, &["commit", "-q", "-m", "another task"]);
    sh(&w.root, &["switch", "-q", "main"]);
}

fn closing_requests(w: &World) -> [Request; 5] {
    [
        Request::LandRebase {},
        Request::RebaseContinue {
            paths: vec!["src/b.rs".into()],
        },
        Request::RebaseAbort {},
        Request::LandAdvance {
            tested: sh(&w.shared(), &["rev-parse", "HEAD"]),
        },
        Request::WorktreeRemove {},
    ]
}

#[test]
fn the_last_member_in_a_broker_pane_lands_and_removes_the_shared_worktree() {
    let mut w = sandboxed(&CLOSING_STEPS);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let left = finish_in_pane(&mut w, &b);
    assert!(left.complete, "{left:?}");
    assert_eq!(w.member_status(&b), "ready");
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    commit_on_the_run_branch(&w, "src/other.rs", "pub fn other() {}\n");

    let report = finish_in_pane(&mut w, &a);

    assert!(report.complete, "{report:?}");
    assert_eq!(statuses(&report)[2], ("land", "passed"));
    assert_eq!(statuses(&report)[3], ("cleanup", "passed"));
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs", "src/other.rs"]);
    assert!(!w.shared().exists());
    for member in [&a, &b] {
        assert_eq!(w.task(member).status, "done");
        assert_eq!(w.member_status(member), "landed");
    }
    assert_eq!(
        (w.changed_files(&a), w.changed_files(&b)),
        ("src/a.rs".into(), "src/b.rs".into())
    );
    let landed_of = "SELECT task_id FROM events WHERE kind = 'landed' AND run_id = ?1";
    assert_eq!(w.text(landed_of, &w.run.run_id), a.task.task_id);
}

#[test]
fn a_group_without_a_commit_closes_in_a_broker_pane() {
    let mut w = sandboxed(&CLOSING_STEPS);
    let (a, b) = w.pair("true");
    assert!(finish_in_pane(&mut w, &b).complete);

    let report = finish_in_pane(&mut w, &a);

    assert!(report.complete, "{report:?}");
    assert!(!w.shared().exists());
    assert_eq!(w.task(&b).status, "done");
}

#[test]
fn a_member_in_a_broker_pane_checks_a_clean_copy_when_a_sibling_file_is_broken() {
    let mut w = sandboxed(&[StepName::Check, StepName::Land]);
    let (_a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    write(&w.shared(), "src/a.rs", "BROKEN {\n");

    let report = finish_in_pane(&mut w, &b);

    assert!(report.complete, "{report:?}");
    assert!(
        note(&report, "check").contains("clean copy of HEAD"),
        "{report:?}"
    );
    assert_eq!(w.member_status(&b), "ready");
    assert_eq!(sh(&w.shared(), &["status", "--porcelain"]), "?? src/a.rs");
    assert_eq!(w.registered_worktrees(), 2);
}

#[test]
fn a_red_check_in_a_broker_pane_names_the_sibling_commit_that_causes_it() {
    let mut w = sandboxed(&[StepName::Check]);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let cause = w.commit(&a, "src/a.rs", "BROKEN {\n");

    let report = finish_in_pane(&mut w, &b);

    let blame = format!("failure comes from sibling commit {cause} (T-1)");
    assert!(note(&report, "check").contains(&blame), "{report:?}");
    assert_eq!(w.registered_worktrees(), 2);
}

#[test]
fn a_check_that_gets_no_clean_copy_fails_with_the_reason() {
    let mut w = sandboxed(&[StepName::Check]);
    let (_a, b) = w.pair(CLEAN_TREE);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    write(&w.shared(), "src/a.rs", "BROKEN {\n");
    let full_disk = script(&w, "full-disk-git", GIT_WITHOUT_WORKTREE_ADD);
    let _server = serve_with(&mut w, &b, full_disk);

    let report = w.finish(&b);

    assert_eq!(statuses(&report)[0], ("check", "failed"));
    let why = note(&report, "check");
    assert!(
        why.contains("cannot check a clean copy") && why.contains("disk full"),
        "{why}"
    );
    assert_eq!(w.member_status(&b), "active");
}

#[test]
fn a_clean_copy_is_not_made_through_a_link_that_the_pane_planted() {
    let mut w = sandboxed(&[StepName::Check]);
    let (_a, b) = w.pair(CLEAN_TREE);
    let elsewhere = w.top.join("elsewhere");
    let name = format!("verify-snapshot-{}", b.task.task_id);
    write(&elsewhere.join(&b.worker).join(&name), "keep.txt", "keep\n");
    std::fs::create_dir_all(&w.tools.evidence_root).unwrap();
    symlink(&elsewhere, w.tools.evidence_root.join(&b.task.task_id)).unwrap();

    for request in [
        Request::CleanCopyNew { of: CopyOf::Head },
        Request::CleanCopyRemove {},
    ] {
        let why = ask(&mut w, &b, &request).unwrap_err().to_string();
        assert!(why.contains("symlink"), "{why}");
    }
    assert!(elsewhere
        .join(&b.worker)
        .join(&name)
        .join("keep.txt")
        .exists());
}

#[test]
fn a_member_with_an_open_sibling_cannot_close_the_group() {
    let mut w = sandboxed(&[StepName::Check, StepName::Land]);
    let (_a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let before = sh(&w.root, &["rev-parse", RUN_BRANCH]);

    for request in closing_requests(&w) {
        let why = ask(&mut w, &b, &request).unwrap_err().to_string();
        assert!(
            why.contains("still has open tasks: T-1"),
            "{request:?}: {why}"
        );
    }

    assert!(w.shared().exists());
    assert_eq!(sh(&w.root, &["rev-parse", RUN_BRANCH]), before);
}

#[test]
fn a_task_outside_the_group_gets_no_land_and_no_copy_of_the_shared_worktree() {
    let mut w = sandboxed(&[StepName::Check, StepName::Land]);
    let (_a, _b) = w.pair("true");
    w.add(&NewTask::work("alone", "alone.md", "dev"));
    let outsider = w.claim();
    let copy = Request::CleanCopyNew { of: CopyOf::Head };

    for request in closing_requests(&w).into_iter().chain([copy]) {
        let why = ask(&mut w, &outsider, &request).unwrap_err().to_string();
        assert!(why.contains("worktree"), "{request:?}: {why}");
    }
    assert!(w.shared().exists());
    assert_eq!(w.registered_worktrees(), 2);
}

#[test]
fn a_group_task_that_did_not_join_the_worktree_cannot_close_the_group() {
    let mut w = sandboxed(&[StepName::Land]);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&grouped("src/b.rs", "true"));
    let b = w.join();
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    let late = w.claim();
    assert!(w.finish(&b).complete);

    let why = ask(&mut w, &late, &Request::LandRebase {}).unwrap_err();

    assert!(why.to_string().contains("still has open tasks"), "{why}");
    assert!(w.shared().exists());
}

#[test]
fn the_last_member_resolves_a_group_conflict_through_the_broker() {
    let mut w = sandboxed(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    let (a, b) = w.pair("true");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(finish_in_pane(&mut w, &b).complete);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    commit_on_the_run_branch(&w, "src/a.rs", "pub fn other() {}\n");
    let stopped = finish_in_pane(&mut w, &a);
    assert_eq!(stopped.stopped_at.as_deref(), Some("land"), "{stopped:?}");
    assert!(note(&stopped, "land").contains("src/a.rs"), "{stopped:?}");
    let again = finish_in_pane(&mut w, &a);
    assert!(
        again.message.contains("a rebase is in progress"),
        "{again:?}"
    );
    write(&w.shared(), "src/a.rs", "pub fn both() {}\n");
    let paths = vec!["src/a.rs".to_string()];
    let resolved = ask(&mut w, &a, &Request::RebaseContinue { paths }).unwrap();
    assert!(resolved.head.is_some(), "{resolved:?}");

    let report = finish_in_pane(&mut w, &a);

    assert!(report.complete, "{report:?}");
    assert_eq!(
        sh(&w.root, &["show", &format!("{RUN_BRANCH}:src/a.rs")]),
        "pub fn both() {}"
    );
    assert_eq!(w.task(&b).status, "done");
}

fn group_root(w: &World, group: &str) -> PathBuf {
    outside_root::of_group(&w.top.join("horch"), &w.run.run_id, group).unwrap()
}

fn pane_of(w: &mut World, member: &Member, group: Option<&str>) -> Server {
    let roots = PaneRoots {
        own: outside_root::of_record(&w.top.join("horch"), &member.worker).unwrap(),
        group: group.map(|g| group_root(w, g)),
    };
    serve_in(w, member, "git".into(), roots)
}

fn new_worktree(pane: &Server) -> anyhow::Result<PathBuf> {
    let request = Request::WorktreeNew {
        name: "feat".into(),
        from: None,
    };
    Ok(broker::send(pane.path(), &request)?.path.unwrap().into())
}

fn commit_in(pane: &Server, dir: &Path, file: &str) -> anyhow::Result<Reply> {
    write(dir, file, "pub fn made() {}\n");
    let request = Request::Commit {
        message: "work".into(),
        paths: vec![file.into()],
    };
    broker::send(pane.path(), &request)
}

fn why_alone(w: &World, task: &Task) -> String {
    let sql = "SELECT text FROM events WHERE kind = 'note' AND task_id = ?1";
    w.text(sql, &task.task_id)
}

#[test]
fn members_in_broker_panes_share_1_worktree_in_the_root_of_the_group_and_land_it() {
    let mut w = sandboxed(&CLOSING_STEPS);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&grouped("src/b.rs", "true"));
    let members = [w.claim(), w.claim()];
    let shared = group_root(&w, "pair").join("G-pair");
    for (member, file) in members.iter().zip(["src/a.rs", "src/b.rs"]) {
        let pane = pane_of(&mut w, member, Some("pair"));
        assert_eq!(new_worktree(&pane).unwrap(), shared);
        commit_in(&pane, &shared, file).unwrap();
    }

    for member in &members {
        let _pane = pane_of(&mut w, member, Some("pair"));
        let report = w.finish(member);
        assert!(report.complete, "{report:?}");
    }

    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert!(!shared.exists());
    assert_eq!(w.task(&members[0]).status, "done");
}

#[test]
fn a_pane_of_another_task_or_group_does_not_write_in_the_group_worktree() {
    let mut w = sandboxed(&CLOSING_STEPS);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&NewTask {
        worktree_group: Some("other".into()),
        ..grouped("src/c.rs", "true")
    });
    w.add(&NewTask::work("alone", "alone.md", "dev"));
    let member = w.claim();
    let pane = pane_of(&mut w, &member, Some("pair"));
    let shared = new_worktree(&pane).unwrap();
    let head = sh(&shared, &["rev-parse", "HEAD"]);

    for group in [Some("other"), None] {
        let outsider = w.claim();
        let pane = pane_of(&mut w, &outsider, group);
        let theirs = new_worktree(&pane).unwrap();
        assert!(!theirs.starts_with(group_root(&w, "pair")), "{theirs:?}");
        write(&shared, "src/c.rs", "pub fn c() {}\n");
        assert!(commit_in(&pane, &theirs, "src/c.rs").is_ok());
    }

    assert_eq!(sh(&shared, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_broker_pane_that_cannot_write_the_group_worktree_works_alone_with_the_reason() {
    let mut w = sandboxed(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&grouped("src/b.rs", "true"));
    let a = w.join();
    let b = w.claim();
    let pane = pane_of(&mut w, &b, Some("pair"));

    let alone = new_worktree(&pane).unwrap();

    assert_ne!(alone, w.shared());
    let task = w.task(&b);
    assert_eq!(
        (task.worktree_mode.as_str(), task.worktree_group),
        ("worktree", None)
    );
    let why = why_alone(&w, &b.task);
    let folder = w.root.join(".worktrees");
    assert!(
        why.contains(&format!("cannot write in {}", folder.display())),
        "{why}"
    );
    assert!(!why.contains("group land"), "{why}");
    assert_eq!(new_worktree(&pane).unwrap(), alone);
    commit_in(&pane, &alone, "src/b.rs").unwrap();
    assert!(w.finish(&b).complete);
    drop(pane);
    w.tools.broker = None;
    w.tools.git = Git::new("git");
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    assert!(w.finish(&a).complete);
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
}

#[test]
fn a_broker_pane_without_the_folder_of_the_group_works_alone() {
    let mut w = sandboxed(&[StepName::Land]);
    w.add(&grouped("src/a.rs", "true"));
    let a = w.claim();
    let pane = pane_of(&mut w, &a, None);

    let alone = new_worktree(&pane).unwrap();

    assert!(!alone.ends_with("G-pair"), "{alone:?}");
    assert!(why_alone(&w, &a.task).contains("without the folder"));
}

#[test]
fn a_pane_without_a_broker_works_alone_when_its_sandbox_closes_the_group_folder() {
    let mut w = sandboxed(&[StepName::Land]);
    w.add(&grouped("src/a.rs", "true"));
    w.add(&grouped("src/b.rs", "true"));
    let a = w.claim();
    let pane = pane_of(&mut w, &a, Some("pair"));
    new_worktree(&pane).unwrap();
    assert!(w.finish(&a).complete);
    let root = group_root(&w, "pair");
    let mode = |bits| std::fs::set_permissions(&root, std::fs::Permissions::from_mode(bits));
    mode(0o500).unwrap();

    let b = w.join();

    mode(0o700).unwrap();
    let why = why_alone(&w, &b.task);
    assert!(why.contains("horch ledger group land pair"), "{why}");
    assert_eq!(w.task(&b).worktree_group, None);
    assert!(w.root.join(".worktrees/T2-pair").is_dir());
}

#[test]
fn a_task_with_work_in_the_group_worktree_keeps_its_group() {
    let mut w = sandboxed(&[StepName::Land]);
    let (a, _b) = w.pair("true");
    let pane = pane_of(&mut w, &a, Some("pair"));

    let why = new_worktree(&pane).unwrap_err().to_string();

    assert!(why.contains("has work in the shared worktree"), "{why}");
    assert_eq!(w.task(&a).worktree_group.as_deref(), Some("pair"));
}
