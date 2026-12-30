use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::Result;

use crate::taskledger::finish::{self, WorktreeRow};
use crate::taskledger::git::Git;
use crate::taskledger::model::{Actor, WorktreeMode};
use crate::taskledger::runs::{self, NewRun};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, NewTask};
use crate::taskledger::workers::{self, NewWorker};
use crate::taskledger::worktree_ops::{create, drop_worktree, take_over};
use crate::test_support::{self, another_writer, git_wrapper};
use crate::vcs::outside_root::PaneRoots;

const OP: &str = "HORCH_TEST_WORKTREE_OP";
const TOP: &str = "HORCH_TEST_WORKTREE_TOP";
const WORKER: &str = "HORCH_TEST_WORKTREE_WORKER";

const DIES_BEFORE_GIT: &str = "horch_dies";
const DIES_AFTER_GIT: &str = "git \"$@\"; horch_dies";

const FAILS_AFTER_GIT: &str = "git \"$@\"; echo 'no git today' >&2; exit 1";

const HALF_ADDED: &str = "git \"$@\"; a=\"$(git rev-parse --absolute-git-dir)/worktrees/spike\"; \
    echo initializing > \"$a/locked\"; rm \"$a/index\"; horch_dies";

const TREE_COMMANDS: &str = "*' worktree add '*|*' worktree remove '*|*' worktree move '*";
const TREE_ADDITION: &str = "*' worktree add '*";
const BRANCH_DELETION: &str = "*' update-ref -d '*";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    First,
    Group,
    Scratch,
    From,
    Drop,
    Move,
}

const OPS: [Op; 6] = [
    Op::First,
    Op::Group,
    Op::Scratch,
    Op::From,
    Op::Drop,
    Op::Move,
];

fn for_each<T: Send>(cases: impl IntoIterator<Item = T>, check: impl Fn(T) + Sync) {
    std::thread::scope(|scope| {
        for case in cases {
            scope.spawn(|| check(case));
        }
    });
}

struct Scene {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    root: PathBuf,
    store: Store,
    run: String,
    worker: String,
    wt: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> String {
    Git::new("git").run(dir, args).unwrap()
}

fn commit(dir: &Path, file: &str) -> String {
    std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
    git(dir, &["rev-parse", "HEAD"])
}

fn repository(top: &Path) -> PathBuf {
    let root = top.join("repo");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(top.join("outside")).unwrap();
    git(&root, &["init", "--quiet", "-b", "main"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.com"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    commit(&root, "README.md");
    git(&root, &["branch", "fleet/r1"]);
    root
}

fn claimed_task(store: &mut Store, root: &Path, op: Op) -> (String, String) {
    let run = NewRun {
        slug: "r1".into(),
        base_branch: Some("main".into()),
        run_branch: Some("fleet/r1".into()),
        ..Default::default()
    };
    let claimed = store.immediate(|tx| {
        let run = runs::create(tx, root, &run)?;
        let mut task = NewTask::work("feature", "t.md", "opus");
        if op == Op::Group {
            task.worktree_mode = WorktreeMode::Group;
            task.worktree_group = Some("shared".into());
        }
        tasks::add(tx, &run, &task, Actor::Orchestrator)?;
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let worker = workers::insert(tx, &new)?;
        workers::supervisor_started(tx, &worker, 4242, Some(1))?;
        workers::agent_started(tx, &worker, 4243, Some(2))?;
        tasks::claim(tx, &worker)?;
        Ok((run.run_id, worker))
    });
    claimed.unwrap()
}

fn scene(op: Op) -> Scene {
    let tmp = tempfile::tempdir().unwrap();
    let top = tmp.path().canonicalize().unwrap();
    let root = repository(&top);
    let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
    let (run, worker) = claimed_task(&mut store, &root, op);
    let plain = Git::new("git");
    let wt = root.join(".worktrees/T1-feat");
    if !matches!(op, Op::First | Op::Group) {
        finish::worktree_new_in(&mut store, &plain, &worker, "feat", None).unwrap();
    }
    if matches!(op, Op::Scratch | Op::From | Op::Move) {
        commit(&wt, "feature.txt");
    }
    if op == Op::From {
        drop_worktree(&mut store, &plain, &run, "T1-feat", "old", true).unwrap();
    }
    Scene {
        _tmp: tmp,
        top,
        root,
        store,
        run,
        worker,
        wt,
    }
}

fn perform(top: &Path, git: &Git, worker: &str, op: Op) -> Result<WorktreeRow> {
    let mut store = Store::open(&top.join("ledger.sqlite3"))?;
    let run = workers::get(store.conn(), worker)?.run_id.unwrap();
    let outside = PaneRoots::from(top.join("outside"));
    let store = &mut store;
    match op {
        Op::First | Op::Group => create(store, git, worker, "feat", None, false, None),
        Op::Scratch => create(store, git, worker, "spike", None, true, None),
        Op::From => create(store, git, worker, "again", Some("main"), false, None),
        Op::Drop => drop_worktree(store, git, &run, "T1-feat", "done with it", false),
        Op::Move => create(store, git, worker, "feat", None, false, Some(&outside)),
    }
}

impl Scene {
    fn git_that(&self, on: &str, does: &str) -> Git {
        git_wrapper(&self.top, on, does)
    }

    fn killed(&self, op: Op, on: &str, does: &str) {
        self.git_that(on, does);
        test_support::assert_child_is_killed(
            "taskledger::worktree_ops::intent::tests::child_runs_1_command",
            &[
                (OP, format!("{op:?}").as_ref()),
                (TOP, self.top.as_ref()),
                (WORKER, self.worker.as_ref()),
            ],
        );
    }

    fn drop_fails_after(&self, removes: &str) -> String {
        let half = format!("for p; do :; done; {removes}; echo half >&2; exit 1");
        let fails = self.git_that(TREE_COMMANDS, &half);
        let failed = perform(&self.top, &fails, &self.worker, Op::Drop).unwrap_err();
        format!("{failed:#}")
    }

    fn next(&self, op: Op) -> Result<WorktreeRow> {
        perform(&self.top, &Git::new("git"), &self.worker, op)
    }

    fn row(&self) -> WorktreeRow {
        let task = workers::get(self.store.conn(), &self.worker).unwrap();
        let row = finish::worktree_of(self.store.conn(), &task.task_id.unwrap());
        row.unwrap().unwrap()
    }

    fn rows(&self, path: &Path) -> Vec<(String, Option<String>)> {
        let conn = self.store.conn();
        let mut stmt = conn
            .prepare("SELECT status, reason FROM worktrees WHERE path = ?1")
            .unwrap();
        let rows = stmt
            .query_map([path.to_string_lossy()], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn folder(&self, op: Op) -> PathBuf {
        match op {
            Op::First => self.wt.clone(),
            Op::Group => self.root.join(".worktrees/G-shared"),
            Op::Scratch => self.root.join(".worktrees/_scratch/spike"),
            Op::From => self.root.join(".worktrees/T1-again"),
            Op::Drop => self.wt.clone(),
            Op::Move => self.top.join("outside/T1-feat"),
        }
    }

    fn assert_whole(&self, row: &WorktreeRow, path: &Path) {
        assert_eq!(Path::new(&row.path), path);
        assert_eq!((row.status.as_str(), row.reason.as_deref()), ("open", None));
        assert!(path.join("README.md").is_file());
        assert_eq!(git(path, &["status", "--porcelain"]), "");
        assert_eq!(
            git(path, &["symbolic-ref", "--short", "HEAD"]),
            row.branch,
            "the folder is on its branch"
        );
    }

    fn assert_dropped(&self, row: &WorktreeRow) {
        assert_eq!(
            (row.status.as_str(), row.reason.as_deref()),
            ("abandoned", Some("done with it"))
        );
        assert!(!self.wt.exists());
        assert!(!Git::new("git").branch_exists(&self.root, &row.branch));
        assert!(!git(&self.root, &["worktree", "list"]).contains("T1-feat"));
    }

    fn assert_done(&self, op: Op, row: &WorktreeRow) {
        match op {
            Op::Drop => self.assert_dropped(row),
            _ => self.assert_whole(row, &self.folder(op)),
        }
        if op == Op::Move {
            assert!(self.folder(op).join("feature.txt").is_file());
            assert!(!self.wt.exists());
        }
        assert_eq!(self.rows(&self.folder(op)).len(), 1);
    }
}

#[test]
#[ignore = "a child of the tests that kill a command"]
fn child_runs_1_command() {
    let top = PathBuf::from(std::env::var_os(TOP).unwrap());
    let named = std::env::var(OP).unwrap();
    let op = OPS.into_iter().find(|op| format!("{op:?}") == named);
    let git = Git::new(top.join("git-wrapper"));
    let worker = std::env::var(WORKER).unwrap();
    perform(&top, &git, &worker, op.unwrap()).unwrap();
}

fn while_git_waits<T>(s: &Scene, op: Op, meanwhile: impl FnOnce() -> T) -> (T, WorktreeRow) {
    let (top, worker) = (&s.top, &s.worker);
    let command = |slow: &Git| perform(top, slow, worker, op).unwrap();
    test_support::while_git_waits(top, TREE_COMMANDS, command, meanwhile)
}

#[test]
fn a_slow_git_command_does_not_block_another_writer() {
    for_each(OPS, |op| {
        let s = scene(op);
        let ledger = s.top.join("ledger.sqlite3");
        let (written, row) = while_git_waits(&s, op, || another_writer(&ledger));
        assert!(written.is_ok(), "{op:?}: {:#}", written.unwrap_err());
        s.assert_done(op, &row);
    });
}

#[test]
fn a_command_that_waited_for_a_drop_of_its_worktree_fails() {
    let s = scene(Op::Drop);
    let row = s.row();
    let drops = s.git_that(TREE_COMMANDS, "sleep 1");
    std::thread::scope(|scope| {
        let dropping = scope.spawn(|| perform(&s.top, &drops, &s.worker, Op::Drop));
        while !super::is_pending(&finish::worktree(s.store.conn(), &row.worktree_id).unwrap()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut store = Store::open(&s.top.join("ledger.sqlite3")).unwrap();
        let taken = take_over(&mut store, &Git::new("git"), &row, &s.worker, None);
        dropping.join().unwrap().unwrap();
        let why = taken.unwrap_err().to_string();
        assert!(why.contains("was dropped"), "{why}");
    });
    s.assert_whole(
        &s.next(Op::First).unwrap(),
        &s.wt.with_file_name("T1-feat-2"),
    );
}

#[test]
fn the_lock_of_a_command_that_lives_never_goes_stale() {
    let s = scene(Op::Drop);
    let id = s.row().worktree_id;
    let _held = super::lock(s.store.conn(), &id, Duration::ZERO).unwrap();
    let file = s.top.join(format!("evidence/locks/wt-{id}.lock"));
    let yesterday = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    std::fs::File::open(&file)
        .unwrap()
        .set_modified(yesterday)
        .unwrap();

    let second = super::lock(s.store.conn(), &id, Duration::ZERO);

    assert!(second.is_err(), "2 commands hold the same worktree");
}

#[test]
fn a_command_leaves_the_running_work_of_another_command_alone() {
    let s = scene(Op::Scratch);
    let git = Git::new("git");
    let (other, spike) = while_git_waits(&s, Op::Scratch, || {
        let mut store = Store::open(&s.top.join("ledger.sqlite3")).unwrap();
        create(&mut store, &git, &s.worker, "other", None, true, None)
    });
    assert_eq!(other.unwrap().status, "open");
    s.assert_done(Op::Scratch, &spike);
}

#[test]
fn the_next_command_repairs_a_command_that_died_before_or_after_git() {
    let deaths = |op| [(op, DIES_BEFORE_GIT), (op, DIES_AFTER_GIT)];
    for_each(OPS.into_iter().flat_map(deaths), |(op, dies)| {
        let s = scene(op);
        s.killed(op, TREE_COMMANDS, dies);

        let row = s.next(op);

        let row = row.unwrap_or_else(|e| panic!("{op:?} {dies}: {e:#}"));
        s.assert_done(op, &row);
    });
}

#[test]
fn a_drop_that_died_after_it_deleted_the_branch_is_finished_by_any_command() {
    for_each([Op::Drop, Op::Scratch], |next| {
        let s = scene(Op::Drop);
        let id = s.row().worktree_id;
        s.killed(Op::Drop, BRANCH_DELETION, DIES_AFTER_GIT);

        s.next(next).unwrap();

        s.assert_dropped(&finish::worktree(s.store.conn(), &id).unwrap());
    });
}

#[test]
fn a_repair_keeps_a_commit_made_after_the_command_died() {
    let cases = [
        (Op::Scratch, DIES_AFTER_GIT, "already exists"),
        (Op::Drop, DIES_BEFORE_GIT, "unpublished commits"),
    ];
    for_each(cases, |(op, dies, refusal)| {
        let s = scene(op);
        s.killed(op, TREE_COMMANDS, dies);
        let folder = s.folder(op);
        let commit = commit(&folder, "work.txt");

        let why = format!("{:#}", s.next(op).unwrap_err());

        assert!(why.contains(refusal), "{op:?}: {why}");
        assert_eq!(git(&folder, &["rev-parse", "HEAD"]), commit);
        assert!(folder.join("work.txt").is_file());
        assert_eq!(s.rows(&folder), [("open".to_string(), None)]);
    });
}

#[test]
fn a_task_gets_its_worktree_back_with_the_commit_made_after_the_command_died() {
    let s = scene(Op::From);
    s.killed(Op::From, TREE_COMMANDS, DIES_AFTER_GIT);
    let commit = commit(&s.folder(Op::From), "work.txt");

    let row = s.next(Op::From).unwrap();

    s.assert_done(Op::From, &row);
    assert_eq!(git(&s.root, &["rev-parse", &row.branch]), commit);
}

#[test]
fn a_dead_drop_keeps_a_branch_that_got_a_commit_after_the_folder_went() {
    let s = scene(Op::Drop);
    let branch = s.row().branch;
    s.killed(Op::Drop, TREE_COMMANDS, DIES_AFTER_GIT);
    let tree = format!("{branch}^{{tree}}");
    let args = ["commit-tree", "-p", &branch, "-m", "late", &tree];
    let late = git(&s.root, &args);
    let reference = format!("refs/heads/{branch}");
    git(&s.root, &["update-ref", &reference, &late]);

    let why = format!("{:#}", s.next(Op::Drop).unwrap_err());

    assert!(why.contains("unpublished commits"), "{why}");
    assert_eq!(git(&s.root, &["rev-parse", &branch]), late);
}

#[test]
fn a_half_removed_folder_is_made_whole_and_then_dropped() {
    let half = "for p; do :; done; rm \"$p/README.md\" \"$p/.git\"; horch_dies";
    let s = scene(Op::Drop);
    s.killed(Op::Drop, TREE_COMMANDS, half);

    s.assert_dropped(&s.next(Op::Drop).unwrap());
}

#[test]
fn a_folder_that_git_removed_halfway_is_made_whole_and_the_next_drop_works() {
    let removals = [
        "rm \"$p/README.md\"",
        "rm \"$p/.git\"",
        "rm \"$p/README.md\" \"$p/.git\"",
    ];
    for_each(removals, |removes| {
        let s = scene(Op::Drop);

        let why = s.drop_fails_after(removes);

        assert!(why.contains("half"), "{removes}: {why}");
        s.assert_whole(&s.row(), &s.wt);
        s.assert_dropped(&s.next(Op::Drop).unwrap());
    });
}

#[test]
fn a_folder_that_git_cannot_restore_stays_until_somebody_removes_it() {
    let removes = "rm \"$p/.git\"; rm -r \"$(git rev-parse --absolute-git-dir)/worktrees/T1-feat\"";
    let s = scene(Op::Drop);
    let first = s.drop_fails_after(removes);
    assert!(first.contains("has no .git file"), "{first}");

    let second = format!("{:#}", s.next(Op::Drop).unwrap_err());

    assert!(second.contains("has no .git file"), "{second}");
    assert!(s.wt.join("README.md").is_file());
    std::fs::remove_dir_all(&s.wt).unwrap();
    s.assert_dropped(&s.next(Op::Drop).unwrap());
}

#[test]
fn a_half_removed_folder_keeps_a_file_that_changed_after_the_command_died() {
    let half = "for p; do :; done; rm \"$p/.git\"; horch_dies";
    let s = scene(Op::Drop);
    s.killed(Op::Drop, TREE_COMMANDS, half);
    std::fs::write(s.wt.join("README.md"), "changed\n").unwrap();

    let why = format!("{:#}", s.next(Op::Drop).unwrap_err());

    assert!(why.contains("uncommitted"), "{why}");
    let kept = std::fs::read_to_string(s.wt.join("README.md")).unwrap();
    assert_eq!(kept, "changed\n");
}

#[test]
fn a_folder_that_git_did_not_finish_stays_and_the_next_one_gets_a_suffix() {
    let s = scene(Op::Scratch);
    s.killed(Op::Scratch, TREE_COMMANDS, HALF_ADDED);

    let row = s.next(Op::Scratch).unwrap();

    let first = s.folder(Op::Scratch);
    s.assert_whole(&row, &first.with_file_name("spike-2"));
    assert!(first.join("README.md").is_file());
    let rows = s.rows(&first);
    assert_eq!(rows[0].0, "abandoned", "{rows:?}");
}

#[test]
fn a_drop_of_a_folder_that_git_did_not_finish_says_that_it_stays() {
    let mut s = scene(Op::Scratch);
    s.killed(Op::Scratch, TREE_COMMANDS, HALF_ADDED);

    let plain = Git::new("git");
    let dropped = drop_worktree(&mut s.store, &plain, &s.run, "spike", "done", false);

    let why = dropped.unwrap_err().to_string();
    assert!(
        why.contains("stays: git did not finish this worktree"),
        "{why}"
    );
    assert!(s.folder(Op::Scratch).join("README.md").is_file());
}

#[test]
fn a_move_that_died_after_the_rename_is_finished() {
    let half = "for p; do o=$q; q=$p; done; mv \"$o\" \"$q\"; horch_dies";
    let s = scene(Op::Move);
    s.killed(Op::Move, TREE_COMMANDS, half);

    s.assert_done(Op::Move, &s.next(Op::Move).unwrap());
}

#[test]
fn a_git_command_that_fails_leaves_the_row_as_it_was() {
    for_each(OPS, |op| {
        let s = scene(op);
        let fails = s.git_that(TREE_COMMANDS, "echo 'no git today' >&2; exit 1");
        let before = s.rows(&s.wt);

        let failed = perform(&s.top, &fails, &s.worker, op).unwrap_err();

        assert!(format!("{failed:#}").contains("no git today"), "{op:?}");
        assert_eq!(s.rows(&s.wt), before, "{op:?}");
        s.assert_done(op, &s.next(op).unwrap());
    });
}

#[test]
fn a_worktree_add_that_fails_after_it_made_the_folder_leaves_nothing() {
    for_each([Op::First, Op::Group, Op::Scratch, Op::From], |op| {
        let s = scene(op);
        let folder = s.folder(op);
        let branches = git(&s.root, &["branch", "--list"]);
        let fails = s.git_that(TREE_ADDITION, FAILS_AFTER_GIT);

        let failed = perform(&s.top, &fails, &s.worker, op).unwrap_err();

        assert!(format!("{failed:#}").contains("no git today"), "{op:?}");
        assert!(!folder.exists(), "{op:?}");
        assert_eq!(s.rows(&folder), [], "{op:?}");
        assert_eq!(git(&s.root, &["branch", "--list"]), branches, "{op:?}");
        s.assert_done(op, &s.next(op).unwrap());
    });
}

#[test]
fn a_worktree_add_that_fails_halfway_does_not_block_the_next_one() {
    let s = scene(Op::Scratch);
    let half = HALF_ADDED.replace("horch_dies", "echo 'no git today' >&2; exit 1");
    let fails = s.git_that(TREE_ADDITION, &half);

    perform(&s.top, &fails, &s.worker, Op::Scratch).unwrap_err();

    let row = s.next(Op::Scratch).unwrap();
    s.assert_whole(&row, &s.folder(Op::Scratch).with_file_name("spike-2"));
}

#[test]
fn a_commit_during_the_drop_checks_stops_the_drop() {
    let s = scene(Op::Drop);
    let commits = format!(
        "git \"$@\"; cd '{}' && git commit --quiet --allow-empty -m late; exit 0",
        s.wt.display()
    );
    let races = s.git_that("*' rev-list '*", &commits);

    let why = perform(&s.top, &races, &s.worker, Op::Drop).unwrap_err();

    assert!(
        why.to_string().contains("changed during the drop checks"),
        "{why:#}"
    );
    assert_eq!(git(&s.wt, &["log", "-1", "--format=%s"]), "late");
    assert_eq!(s.rows(&s.wt), [("open".to_string(), None)]);
}
