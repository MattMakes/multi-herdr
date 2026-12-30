use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Barrier;

use horch_core::taskledger::finish::WorktreeRow;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, TaskWaitReason, WorkerStatus, WorktreeMode};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Task, Wait};
use horch_core::taskledger::wait_reason::{self, TaskWait};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{worktree_ops, Store};

const GROUP: &str = "monolith-split";
const NOW: &str = "2026-12-20T10:00:00Z";
const RUN_BRANCH: &str = "fleet/r1";
const GROUP_BRANCH: &str = "fleet/r1-G-monolith-split";

struct World {
    dir: tempfile::TempDir,
    root: PathBuf,
    git: Git,
    store: Store,
    run: Run,
}

fn sh(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {err}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit(dir: &Path, message: &str) -> String {
    sh(dir, &["commit", "-q", "--allow-empty", "-m", message]);
    sh(dir, &["rev-parse", "HEAD"])
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("repo");
    std::fs::create_dir(&root).unwrap();
    sh(&root, &["init", "-q", "-b", "main"]);
    commit(&root, "init");
    sh(&root, &["switch", "-q", "-c", RUN_BRANCH]);
    commit(&root, "break down the monolith");
    sh(&root, &["switch", "-q", "main"]);
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let new = NewRun {
        slug: "r1".into(),
        base_branch: Some("main".into()),
        run_branch: Some(RUN_BRANCH.into()),
        ..Default::default()
    };
    let run = store.immediate(|tx| runs::create(tx, &root, &new)).unwrap();
    World {
        dir,
        root,
        git: Git::new("git"),
        store,
        run,
    }
}

fn grouped(own: &'static str) -> impl FnOnce(&mut NewTask) {
    move |t| {
        t.worktree_group = Some(GROUP.into());
        t.own = vec![own.into()];
    }
}

impl World {
    fn add(&self, name: &str, shape: impl FnOnce(&mut NewTask)) -> Task {
        let mut new = NewTask::work(name, &format!("{name}.md"), "dev");
        shape(&mut new);
        tasks::add(self.store.conn(), &self.run, &new, Actor::Orchestrator).unwrap()
    }

    fn worker(&self) -> String {
        let new = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        workers::insert(self.store.conn(), &new).unwrap()
    }

    fn claim(&mut self) -> (String, Task) {
        let worker = self.worker();
        match self
            .store
            .immediate(|tx| tasks::claim(tx, &worker))
            .unwrap()
        {
            ClaimOutcome::Claimed(claimed) => (worker, claimed.task),
            ClaimOutcome::NoTask { .. } => panic!("no startable task for {worker}"),
        }
    }

    fn set_status(&self, task: &Task, status: &str) {
        self.store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                [task.task_id.as_str(), status],
            )
            .unwrap();
    }

    fn startable(&self) -> Vec<String> {
        tasks::startable(self.store.conn(), &self.run.run_id)
            .unwrap()
            .iter()
            .map(Task::short)
            .collect()
    }

    fn board_waits(&self) -> Vec<(String, Wait)> {
        tasks::waits(self.store.conn(), &self.run.run_id)
            .unwrap()
            .into_iter()
            .map(|(task, wait)| (task.short(), wait))
            .collect()
    }

    fn recorded_wait(&self, task: &Task) -> TaskWait {
        let snapshot =
            wait_reason::load(self.store.conn(), &self.run.run_id, BTreeMap::new(), NOW).unwrap();
        wait_reason::classify_task_waits(&snapshot)
            .remove(&task.task_id)
            .unwrap()
    }

    fn join(&mut self, worker: &str) -> anyhow::Result<WorktreeRow> {
        worktree_ops::create(&mut self.store, &self.git, worker, GROUP, None, false, None)
    }

    fn text_rows(&self, sql: &str) -> Vec<String> {
        self.store
            .conn()
            .prepare(sql)
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn members(&self) -> Vec<String> {
        self.text_rows(
            "SELECT concat_ws('|', t.seq, m.worker_id, m.member_status, m.start_commit, m.ready_at)
             FROM worktree_group_tasks m JOIN tasks t USING (task_id) ORDER BY t.seq",
        )
    }

    fn worktree_folders(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.root.join(".worktrees"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn wait(reason: TaskWaitReason, cause: &str) -> TaskWait {
    TaskWait {
        reason,
        sub_reason: None,
        cause_ref: Some(cause.into()),
    }
}

const TO_VERSION_14: &str = "
    DROP TABLE task_loops;
    DROP TABLE task_gates;
    DROP TABLE worktree_group_tasks;
    DROP TABLE task_commits;
    DROP INDEX worktrees_one_open_group;
    ALTER TABLE worktrees DROP COLUMN group_name;
    ALTER TABLE tasks DROP COLUMN worktree_group;
    PRAGMA writable_schema = ON;
    UPDATE sqlite_master SET sql = replace(sql, '''worktree'', ''group''', '''worktree''')
        WHERE name = 'tasks';
    PRAGMA writable_schema = RESET;
    PRAGMA user_version = 14;";

const VERSION_14_ROWS: &str = "
    INSERT INTO task_waits (run_id, task_id, reason, started_at) SELECT run_id, task_id, 'held', 'w' FROM tasks;
    INSERT INTO task_conflicts (run_id, files_json, at) SELECT run_id, '[\"a.rs\"]', 'c' FROM runs;
    INSERT INTO task_changed_files SELECT task_id, 'w1', 'src/a.rs' FROM tasks;
    INSERT INTO run_states (run_id, state, started_at) SELECT run_id, 'working', 's' FROM runs;
    INSERT INTO searches (kind, source, query_terms, query_sha256, at)
        VALUES ('skill', 'skills_search', 2, 'sha', 'q');
    INSERT INTO run_merges (run_id, outcome, conditions_json, actor, at)
        SELECT run_id, 'blocked', '[]', 'horch', 'm' FROM runs;";

const VERSION_14_TABLES: [(&str, &str); 7] = [
    ("task_waits", "task_id, reason, started_at"),
    ("task_conflicts", "run_id, files_json, at"),
    ("task_changed_files", "task_id, worker_id, path"),
    ("run_states", "run_id, state, started_at"),
    ("searches", "kind, source, query_terms, query_sha256, at"),
    ("run_merges", "run_id, outcome, conditions_json, actor, at"),
    ("events", "event_id, run_id, task_id, kind, text"),
];

impl World {
    fn version_14_rows(&self) -> Vec<Vec<String>> {
        VERSION_14_TABLES
            .iter()
            .map(|(table, columns)| {
                self.text_rows(&format!(
                    "SELECT concat_ws('|', {columns}) FROM {table} ORDER BY 1"
                ))
            })
            .collect()
    }
}

#[test]
fn a_version_14_ledger_keeps_its_tasks_and_run_facts_and_takes_groups() {
    let mut w = world();
    let old = w.add("old", |t| {
        t.worktree_mode = WorktreeMode::Shared;
        t.skills = vec!["tdd".into()];
        t.check_none = true;
    });
    w.store.conn().execute_batch(TO_VERSION_14).unwrap();
    let grouped_update = "UPDATE tasks SET worktree_mode = 'group'";
    assert!(w.store.conn().execute(grouped_update, []).is_err());
    w.store.conn().execute_batch(VERSION_14_ROWS).unwrap();
    let before = w.version_14_rows();
    assert!(before.iter().all(|rows| !rows.is_empty()), "{before:?}");

    w.store = Store::open(&w.dir.path().join("ledger.sqlite3")).unwrap();

    assert_eq!(tasks::get(w.store.conn(), &old.task_id).unwrap(), old);
    assert_eq!(w.version_14_rows(), before);
    let new = w.add("new", grouped("src/a.rs"));
    assert_eq!(new.worktree_mode, "group");
}

#[test]
fn disjoint_members_of_a_group_run_at_the_same_time() {
    let mut w = world();
    let a = w.add("a", grouped("src/a.rs"));
    let b = w.add("b", grouped("src/b.rs"));
    w.worker();

    assert_eq!(w.startable(), ["T-1", "T-2"]);
    assert_eq!(w.claim().1.task_id, a.task_id);
    assert_eq!(w.board_waits(), []);
    assert_eq!(
        w.recorded_wait(&b).reason,
        TaskWaitReason::WorkerOnItsWay,
        "the spare worker takes it next"
    );
    assert_eq!(w.claim().1.task_id, b.task_id);
}

#[test]
fn members_of_a_group_with_the_same_file_run_one_after_the_other() {
    let mut w = world();
    w.add("a", grouped("src"));
    let b = w.add("b", grouped("src/b.rs"));
    w.claim();

    let held = Wait::FileHeld {
        path: "src/b.rs".into(),
        by: "T-1".into(),
    };
    assert_eq!(w.board_waits(), [("T-2".to_string(), held)]);
    assert_eq!(
        w.recorded_wait(&b),
        wait(TaskWaitReason::OwnOverlap, "src/b.rs (T-1)")
    );
}

#[test]
fn shared_checkout_tasks_stay_serial_beside_a_running_group() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    w.add("b", |t| t.worktree_mode = WorktreeMode::Shared);
    let c = w.add("c", |t| t.worktree_mode = WorktreeMode::Shared);
    w.claim();
    assert_eq!(w.claim().1.short(), "T-2");

    let serial = Wait::SharedCheckout {
        running: "T-2".into(),
    };
    assert_eq!(w.board_waits(), [("T-3".to_string(), serial)]);
    assert_eq!(
        w.recorded_wait(&c),
        wait(TaskWaitReason::SharedCheckout, "T-2")
    );
}

#[test]
fn a_task_outside_the_group_waits_until_its_member_lands() {
    let mut w = world();
    let member = w.add("b", grouped("src/b.rs"));
    let outside = w.add("d", |t| t.blocked_by = vec!["T-1".into()]);
    w.claim();
    w.set_status(&member, "landing");

    let blocked = Wait::BlockedBy {
        task: "T-1".into(),
        status: "landing".into(),
    };
    assert_eq!(w.board_waits(), [("T-2".to_string(), blocked)]);
    assert_eq!(
        w.recorded_wait(&outside),
        wait(TaskWaitReason::BlockedBy, "T-1 (landing)")
    );

    w.set_status(&member, "done");
    assert_eq!(w.startable(), ["T-2"]);
}

fn join_at_the_same_time(w: &World, workers: &[&str]) -> Vec<WorktreeRow> {
    let ledger = w.dir.path().join("ledger.sqlite3");
    let start = Barrier::new(workers.len());
    let join = |worker: &str| {
        let mut store = Store::open(&ledger).unwrap();
        let git = Git::new("git");
        start.wait();
        worktree_ops::create(&mut store, &git, worker, GROUP, None, false, None).unwrap()
    };
    std::thread::scope(|s| {
        let joins: Vec<_> = workers.iter().map(|id| s.spawn(|| join(id))).collect();
        joins.into_iter().map(|j| j.join().unwrap()).collect()
    })
}

#[test]
fn two_workers_that_join_at_once_share_1_worktree() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    w.add("b", grouped("src/b.rs"));
    let (first, _) = w.claim();
    let (second, _) = w.claim();

    let rows = join_at_the_same_time(&w, &[&first, &second]);

    let tip = sh(&w.root, &["rev-parse", RUN_BRANCH]);
    let path = w.root.join(".worktrees/G-monolith-split");
    assert_eq!(rows[0], rows[1]);
    assert_eq!(rows[0].path, path.to_string_lossy());
    assert_eq!(rows[0].branch, GROUP_BRANCH);
    assert_eq!(rows[0].base_commit.as_deref(), Some(tip.as_str()));
    assert_eq!(w.worktree_folders(), ["G-monolith-split"]);
    assert_eq!(sh(&path, &["branch", "--show-current"]), GROUP_BRANCH);
    assert_eq!(w.text_rows("SELECT group_name FROM worktrees"), [GROUP]);
    assert_eq!(
        w.members(),
        [
            format!("1|{first}|active|{tip}"),
            format!("2|{second}|active|{tip}")
        ]
    );
}

#[test]
fn the_next_worker_of_a_reaped_member_joins_the_same_worktree_at_its_head() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    w.add("b", grouped("src/b.rs"));
    let (dead, task) = w.claim();
    let (sibling, _) = w.claim();
    let made = w.join(&dead).unwrap();
    w.join(&sibling).unwrap();
    let start = made.base_commit.clone().unwrap();
    let head = commit(Path::new(&made.path), "work of the sibling");
    w.store
        .immediate(|tx| {
            workers::end(tx, &dead, WorkerStatus::Stopped, "reaped", None)?;
            tasks::requeue(tx, &task.task_id, "the worker died")
        })
        .unwrap();
    let (next, again) = w.claim();
    assert_eq!(again.task_id, task.task_id);

    assert_eq!(w.join(&next).unwrap(), made);

    assert_eq!(w.worktree_folders(), ["G-monolith-split"]);
    assert_eq!(
        w.members(),
        [
            format!("1|{next}|active|{head}"),
            format!("2|{sibling}|active|{start}")
        ]
    );
    let late = w.join(&dead).unwrap_err().to_string();
    assert!(late.contains("no longer owns"), "{late}");
}

#[test]
fn a_group_worktree_on_another_branch_takes_no_new_member() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    w.add("b", grouped("src/b.rs"));
    let (first, _) = w.claim();
    let (second, _) = w.claim();
    let made = w.join(&first).unwrap();
    sh(Path::new(&made.path), &["switch", "-q", "-c", "elsewhere"]);

    let why = w.join(&second).unwrap_err().to_string();

    assert!(
        why.contains("elsewhere") && why.contains(GROUP_BRANCH),
        "{why}"
    );
    assert_eq!(w.members().len(), 1);
}

#[test]
fn a_group_that_lands_takes_no_new_member() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    w.add("b", grouped("src/b.rs"));
    let (first, _) = w.claim();
    let (second, _) = w.claim();
    w.join(&first).unwrap();
    w.store
        .conn()
        .execute("UPDATE worktrees SET status = 'landing'", [])
        .unwrap();

    let why = w.join(&second).unwrap_err().to_string();

    assert!(why.contains("is landing"), "{why}");
    assert_eq!(w.members().len(), 1);
}

#[test]
fn a_group_worktree_starts_only_from_the_run_branch() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    let (worker, _) = w.claim();

    let made = worktree_ops::create(
        &mut w.store,
        &w.git,
        &worker,
        GROUP,
        Some("main"),
        false,
        None,
    );

    let why = made.unwrap_err().to_string();
    assert!(why.contains(RUN_BRANCH), "{why}");
    assert!(!w.root.join(".worktrees").exists());
}

#[test]
fn a_spawn_makes_no_isolated_worktree_for_a_grouped_task() {
    let mut w = world();
    w.add("a", grouped("src/a.rs"));
    let worker = w.worker();

    let reserved = w
        .store
        .immediate(|tx| tasks::reserve_for_worktree(tx, &worker))
        .unwrap();

    assert_eq!(reserved, None);
}
