#![cfg(unix)]

use std::cell::Cell;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::clock;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};
use horch_core::roster::Roster;
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{QuotaFile, QuotaView};
use horch_core::runtime::machine::{GpuClass, Known, MachineSnapshot};
use horch_core::taskledger::auto_spawn::{
    self, Capacity, SpawnOutcome, SpawnRequest, SpawnedWorker, Spawner,
};
use horch_core::taskledger::finish::{self, cleanup, WorktreeRow};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, StepStatus};
use horch_core::taskledger::outbox;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::watchdog;
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const TICKS: i64 = 1000;
const TICK_S: i64 = 31;
const RUN_BRANCH: &str = "fleet/r1";
const WORKSPACE: &str = "sp1";

struct Ledger {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

impl Ledger {
    fn with_1_task(root: &Path, dir: tempfile::TempDir) -> Ledger {
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            workspace_id: Some(WORKSPACE.into()),
            base_branch: Some("main".into()),
            run_branch: Some(RUN_BRANCH.into()),
            ..Default::default()
        };
        let run = store.immediate(|tx| runs::create(tx, root, &new)).unwrap();
        let task = NewTask::work("feature", "t.md", "dev");
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        Ledger { dir, store, run }
    }

    fn texts(&self, sql: &str) -> Vec<String> {
        let mut stmt = self.store.conn().prepare(sql).unwrap();
        let texts = stmt.query_map([], |r| r.get(0)).unwrap();
        texts.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn events(&self, kind: &str) -> Vec<String> {
        self.texts(&format!(
            "SELECT text FROM events WHERE kind = '{kind}' ORDER BY event_id"
        ))
    }

    fn failed_launches(&self) -> Vec<String> {
        self.texts("SELECT end_reason FROM workers WHERE status = 'launch_failed' ORDER BY rowid")
    }

    fn wakes(&self) -> Vec<String> {
        let rows = outbox::of_run(self.store.conn(), &self.run.run_id).unwrap();
        rows.into_iter().map(|row| row.text).collect()
    }
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git").arg("-C").arg(dir).args(args).output();
    let done = done.unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "git {args:?}: {stderr}");
}

fn repository(top: &Path) -> PathBuf {
    let root = top.join("repo");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "-b", "main"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.com"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "-m", "base"]);
    git(&root, &["branch", RUN_BRANCH]);
    root
}

struct ReadOnlyFolder(PathBuf);

impl ReadOnlyFolder {
    fn new(folder: PathBuf) -> ReadOnlyFolder {
        std::fs::set_permissions(&folder, Permissions::from_mode(0o555)).unwrap();
        ReadOnlyFolder(folder)
    }
}

impl Drop for ReadOnlyFolder {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, Permissions::from_mode(0o755));
    }
}

fn worktree_of_a_claimed_task(ledger: &mut Ledger, git: &Git) -> WorktreeRow {
    let new = NewWorker {
        run_id: ledger.run.run_id.clone(),
        persona: "dev".into(),
        ..Default::default()
    };
    let worker = ledger
        .store
        .immediate(|tx| {
            let id = workers::insert(tx, &new)?;
            workers::supervisor_started(tx, &id, 4242, Some(1))?;
            workers::agent_started(tx, &id, 4243, Some(2))?;
            tasks::claim(tx, &id)?;
            Ok(id)
        })
        .unwrap();
    finish::worktree_new_in(&mut ledger.store, git, &worker, "feat", None).unwrap()
}

#[test]
fn a_worktree_that_git_cannot_delete_writes_1_event_in_1000_tries() {
    let dir = tempfile::tempdir().unwrap();
    let root = repository(&dir.path().canonicalize().unwrap());
    let mut ledger = Ledger::with_1_task(&root, dir);
    let git = Git::new("git");
    let worktree = worktree_of_a_claimed_task(&mut ledger, &git);
    let name = Path::new(&worktree.path).file_name().unwrap();
    let _entry = ReadOnlyFolder::new(root.join(".git/worktrees").join(name));

    for tick in 0..TICKS {
        let tried = cleanup::remove(&ledger.store, &git, &worktree, RUN_BRANCH, None).unwrap();
        assert_eq!(tried.status, StepStatus::Failed, "tick {tick}: {tried:?}");
    }

    let events = ledger.events("cleanup_failed");
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(events[0].contains("failed to delete"), "{events:?}");
}

struct FailingSpawner<'a> {
    ledger: &'a Path,
    now: DateTime<Utc>,
    tries: &'a Cell<i64>,
    outcome: fn(String) -> SpawnOutcome,
}

impl Spawner for FailingSpawner<'_> {
    fn spawn(&self, request: &SpawnRequest<'_>) -> SpawnOutcome {
        self.tries.set(self.tries.get() + 1);
        let new = NewWorker {
            run_id: request.run.run_id.clone(),
            persona: request.persona.into(),
            workspace_id: request.run.workspace_id.clone(),
            target_task_id: Some(request.task_id.into()),
            ..Default::default()
        };
        let mut store = Store::open(self.ledger).unwrap();
        store
            .immediate(|tx| {
                let id = workers::insert(tx, &new)?;
                let reason = format!(
                    "launch of {id} failed splitting a pane: space {WORKSPACE} not found in herdr-app ls"
                );
                let outcome = (self.outcome)(reason.clone());
                let row_reason = match &outcome {
                    SpawnOutcome::Refused { reason, .. } => {
                        format!("REFUSED: dev cannot start. {reason}")
                    }
                    _ => reason,
                };
                workers::launch_failed(tx, &id, &row_reason)?;
                tx.execute(
                    "UPDATE workers SET ended_at = ?2 WHERE worker_id = ?1",
                    [&id, &clock::stamp(self.now)],
                )?;
                Ok(outcome)
            })
            .unwrap()
    }
}

fn idle_machine() -> MachineSnapshot {
    MachineSnapshot {
        os: "linux".into(),
        arch: "x86_64".into(),
        cpus: Known::Unknown,
        load_average_1m: None,
        mem_total_bytes: Known::Unknown,
        mem_available_bytes: Known::Unknown,
        disk_free_bytes: Known::Unknown,
        disk_total_bytes: Known::Unknown,
        gpu: GpuClass::Unknown,
        max_open_files: Known::Unknown,
        max_processes: Known::Unknown,
    }
}

fn spawn_tick(ledger: &mut Ledger, spawner: &FailingSpawner<'_>) -> Vec<SpawnedWorker> {
    let policy = Policy::default();
    let quota = QuotaView::new(QuotaFile::default(), spawner.now, policy.clone(), false);
    let capacity = Capacity {
        foreign_ledger: None,
        policy: &policy,
        machine: &idle_machine(),
        quota: &quota,
        roster: &Roster::default(),
    };
    let run_id = &ledger.run.run_id;
    let pass = auto_spawn::reconcile_spawns(&mut ledger.store, run_id, &capacity, spawner).unwrap();
    for wake in watchdog::decision_wakes(ledger.store.conn(), &pass.decisions).unwrap() {
        outbox::write_now(&ledger.store, run_id, |_| Ok(Some(wake))).unwrap();
    }
    pass.spawned
}

fn ledger_after_1000_failing_ticks(outcome: fn(String) -> SpawnOutcome) -> (Ledger, i64) {
    let mut ledger = Ledger::with_1_task(Path::new("/repo"), tempfile::tempdir().unwrap());
    let path = ledger.dir.path().join("ledger.sqlite3");
    let start = clock::now();
    let tries = Cell::new(0);
    for tick in 0..TICKS {
        let spawner = FailingSpawner {
            ledger: &path,
            now: start + TimeDelta::seconds(tick * TICK_S),
            tries: &tries,
            outcome,
        };
        assert_eq!(spawn_tick(&mut ledger, &spawner), []);
    }
    (ledger, tries.get())
}

#[test]
fn a_gone_workspace_writes_1_failed_launch_and_1_wake_in_1000_ticks() {
    let (ledger, tries) =
        ledger_after_1000_failing_ticks(|reason| SpawnOutcome::WorkspaceGone { reason });

    let failed = ledger.failed_launches();
    assert_eq!((tries, failed.len()), (1, 1), "{failed:?}");
    assert_eq!(ledger.events("auto_spawn_refused").len(), 1);
    let wakes = ledger.wakes();
    assert_eq!(wakes.len(), 1, "{wakes:?}");
    assert!(wakes[0].contains("the workspace of the run is gone"));
}

#[test]
fn a_launch_that_always_fails_writes_3_failed_launches_and_1_wake_in_1000_ticks() {
    let (ledger, tries) = ledger_after_1000_failing_ticks(|reason| SpawnOutcome::Failed { reason });

    let failed = ledger.failed_launches();
    assert_eq!((tries, failed.len()), (3, 3), "{failed:?}");
    assert_eq!(ledger.events("auto_spawn_refused").len(), 2);
    let wakes = ledger.wakes();
    assert_eq!(wakes.len(), 1, "{wakes:?}");
    assert!(wakes[0].contains("horch stopped its launch tries"));
}

#[test]
fn an_exhausted_pool_writes_15_failed_launches_in_1000_ticks() {
    let (ledger, tries) = ledger_after_1000_failing_ticks(|_| SpawnOutcome::Refused {
        pool: "unknown".into(),
        reason: "unknown exhausted (7d 100%).".into(),
    });

    let failed = ledger.failed_launches();
    assert_eq!((tries, failed.len()), (15, 15), "{failed:?}");
    let refused = ledger.events("auto_spawn_refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("usage_limit"), "{refused:?}");
}
