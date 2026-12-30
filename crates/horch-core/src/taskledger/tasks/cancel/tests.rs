use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use super::{remove_empty_worktrees, CancelledWorktree, EmptyWorktreeRemoval};
use crate::procid;
use crate::runtime::MapEnv;
use crate::taskledger::finish::{self, WorktreeRow};
use crate::taskledger::git::Git;
use crate::taskledger::model::Actor;
use crate::taskledger::runs::{self, NewRun};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, NewTask, Task};
use crate::taskledger::workers::{self, NewWorker};
use crate::taskledger::worktree_ops::{self, drop_worktree};
use crate::vcs::outside_root::PaneRoots;

const RULE: &str = "---\nhorch-rule: 1\nid: rust-a\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule.\n\nText.\n";

struct Scene {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    root: PathBuf,
    store: Store,
    worker: String,
    task: Task,
    wt: WorktreeRow,
}

fn git(dir: &Path, args: &[&str]) -> String {
    Git::new("git").run(dir, args).unwrap()
}

fn commit(dir: &Path, file: &str) {
    std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
}

fn repository(top: &Path) -> PathBuf {
    let root = top.join("repo");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(top.join("outside")).unwrap();
    git(&root, &["init", "--quiet", "-b", "main"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.com"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    std::fs::write(root.join(".gitignore"), ".env\n.worktrees/\n").unwrap();
    std::fs::write(root.join("lib.rs"), "\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "start"]);
    git(&root, &["branch", "fleet/r1"]);
    root
}

fn sleeper(folder: &Path) -> Child {
    Command::new("sleep")
        .arg("60")
        .current_dir(folder)
        .spawn()
        .unwrap()
}

fn end(mut child: Child) {
    child.kill().unwrap();
    child.wait().unwrap();
}

fn record_agent(store: &Store, worker: &str, agent: &Child) {
    let started = procid::start_time(agent.id());
    assert!(started.is_some());
    workers::agent_started(store.conn(), worker, agent.id(), started).unwrap();
}

fn claimed_task(store: &mut Store, root: &Path) -> (String, Task) {
    let run = NewRun {
        slug: "r1".into(),
        base_branch: Some("main".into()),
        run_branch: Some("fleet/r1".into()),
        ..Default::default()
    };
    let claimed = store.immediate(|tx| {
        let run = runs::create(tx, root, &run)?;
        let task = NewTask::work("feature", "t.md", "opus");
        let task = tasks::add(tx, &run, &task, Actor::Orchestrator)?;
        let new = NewWorker {
            run_id: run.run_id,
            persona: "opus".into(),
            ..Default::default()
        };
        let worker = workers::insert(tx, &new)?;
        tasks::claim(tx, &worker)?;
        Ok((worker, task))
    });
    claimed.unwrap()
}

impl Scene {
    fn new() -> Scene {
        Scene::with_roots(|_| None)
    }

    fn outside_the_project() -> Scene {
        Scene::with_roots(|top| {
            Some(PaneRoots {
                own: top.join("outside"),
                group: None,
            })
        })
    }

    fn with_roots(roots: impl Fn(&Path) -> Option<PaneRoots>) -> Scene {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = repository(&top);
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let (worker, task) = claimed_task(&mut store, &root);
        let agent = sleeper(&top);
        record_agent(&store, &worker, &agent);
        end(agent);
        let roots = roots(&top);
        let plain = Git::new("git");
        let wt = worktree_ops::create(
            &mut store,
            &plain,
            &worker,
            "feat",
            None,
            false,
            roots.as_ref(),
        );
        Scene {
            wt: wt.unwrap(),
            _tmp: tmp,
            top,
            root,
            store,
            worker,
            task,
        }
    }

    fn folder(&self) -> &Path {
        Path::new(&self.wt.path)
    }

    fn cancel(&mut self) -> Vec<CancelledWorktree> {
        let task = self.task.task_id.clone();
        self.store
            .immediate(|tx| tasks::cancel(tx, &tasks::get(tx, &task)?, "planned twice"))
            .unwrap();
        self.settle()
    }

    fn settle(&mut self) -> Vec<CancelledWorktree> {
        let env = MapEnv::new(&self.top)
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", &self.top.to_string_lossy());
        let removal = EmptyWorktreeRemoval {
            git: Path::new("git"),
            hooks: &self.top.join("hooks"),
            env: &env,
            user_rules: &self.top.join("rules"),
            wait: Duration::from_millis(200),
        };
        remove_empty_worktrees(&mut self.store, &self.task, &removal).unwrap()
    }

    fn assert_kept(&self, settled: &[CancelledWorktree], why: &str) {
        let [wt] = settled else {
            panic!("{} worktrees", settled.len())
        };
        let kept = wt.kept.as_deref().unwrap_or("removed");
        assert!(kept.contains(why), "{kept}");
        assert!(self.folder().exists());
        git(&self.root, &["rev-parse", "--verify", &self.wt.branch]);
        let status = finish::worktree(self.store.conn(), &self.wt.worktree_id).unwrap();
        assert_eq!(status.status, "abandoned");
        assert_eq!(self.removal_events(), Vec::<String>::new());
    }

    fn assert_removed(&self, settled: &[CancelledWorktree]) {
        let kept: Vec<_> = settled.iter().map(|wt| wt.kept.as_deref()).collect();
        assert_eq!(kept, [None]);
        assert!(!self.folder().exists());
        assert!(!Git::new("git").branch_exists(&self.root, &self.wt.branch));
        let listed = git(&self.root, &["worktree", "list", "--porcelain"]);
        assert!(!listed.contains(&self.wt.path), "{listed}");
        assert_eq!(self.removal_events().len(), 1);
    }

    fn removal_events(&self) -> Vec<String> {
        let mut stmt = self
            .store
            .conn()
            .prepare("SELECT text FROM events WHERE kind = 'cleaned' AND task_id = ?1")
            .unwrap();
        let texts = stmt.query_map([&self.task.task_id], |r| r.get(0)).unwrap();
        texts.collect::<rusqlite::Result<_>>().unwrap()
    }
}

#[test]
fn an_empty_worktree_goes_with_its_branch_and_leaves_1_event() {
    let mut s = Scene::new();
    let settled = s.cancel();
    s.assert_removed(&settled);
    let event = &s.removal_events()[0];
    for part in [&s.wt.path, &s.wt.branch, "T-1 was cancelled", "It was safe"] {
        assert!(event.contains(part), "{event}");
    }
}

#[test]
fn an_empty_worktree_outside_the_project_goes_too() {
    let mut s = Scene::outside_the_project();
    assert!(!s.folder().starts_with(&s.root));
    let settled = s.cancel();
    s.assert_removed(&settled);
}

fn assert_work_is_kept(work: impl Fn(&Path), why: &str) {
    let mut s = Scene::new();
    work(s.folder());
    let settled = s.cancel();
    s.assert_kept(&settled, why);
}

#[test]
fn a_commit_keeps_the_worktree() {
    assert_work_is_kept(|folder| commit(folder, "a.rs"), "moved after its start");
}

#[test]
fn a_commit_that_was_reset_keeps_the_worktree() {
    let work = |folder: &Path| {
        commit(folder, "a.rs");
        git(folder, &["reset", "--quiet", "--hard", "HEAD~1"]);
    };
    assert_work_is_kept(work, "HEAD was on another commit");
}

#[test]
fn a_changed_file_keeps_the_worktree() {
    let work = |folder: &Path| std::fs::write(folder.join("lib.rs"), "fn a() {}\n").unwrap();
    assert_work_is_kept(work, "lib.rs");
}

#[test]
fn a_changed_file_that_git_was_told_to_skip_keeps_the_worktree() {
    let work = |folder: &Path| {
        git(folder, &["update-index", "--assume-unchanged", "lib.rs"]);
        std::fs::write(folder.join("lib.rs"), "fn a() {}\n").unwrap();
    };
    assert_work_is_kept(work, "h lib.rs");
}

#[test]
fn an_untracked_file_keeps_the_worktree() {
    let work = |folder: &Path| std::fs::write(folder.join("notes.txt"), "idea\n").unwrap();
    assert_work_is_kept(work, "?? notes.txt");
}

#[test]
fn an_ignored_file_keeps_the_worktree() {
    let work = |folder: &Path| std::fs::write(folder.join(".env"), "KEY=1\n").unwrap();
    assert_work_is_kept(work, "!! .env");
}

#[test]
fn a_stash_keeps_the_worktree() {
    let work = |folder: &Path| {
        std::fs::write(folder.join("lib.rs"), "fn a() {}\n").unwrap();
        git(folder, &["stash", "push", "--quiet"]);
    };
    assert_work_is_kept(work, "has a stash");
}

#[test]
fn a_live_process_in_the_folder_keeps_the_worktree() {
    let mut s = Scene::new();
    let process = sleeper(s.folder());
    let settled = s.cancel();
    let pid = process.id();
    end(process);
    s.assert_kept(&settled, &format!("the process {pid} works in it"));
}

#[test]
fn a_worker_that_is_not_proved_dead_keeps_the_worktree() {
    let mut s = Scene::new();
    let agent = sleeper(&s.top);
    record_agent(&s.store, &s.worker, &agent);
    let settled = s.cancel();
    let pid = agent.id();
    end(agent);
    s.assert_kept(&settled, &format!("the process {pid} of its worker"));

    let forget = "UPDATE workers SET agent_pid = NULL";
    s.store.conn().execute(forget, []).unwrap();
    let settled = s.settle();
    s.assert_kept(&settled, "no PID of its worker");

    let move_away = "UPDATE workers SET agent_pid = 1, host = 'another-host'";
    s.store.conn().execute(move_away, []).unwrap();
    let settled = s.settle();
    s.assert_kept(&settled, "did not run on this host");
}

#[test]
fn a_folder_that_somebody_else_made_at_the_path_stays() {
    let mut s = Scene::new();
    let folder = s.folder().to_path_buf();
    std::fs::remove_dir_all(&folder).unwrap();
    git(
        &s.top,
        &["clone", "--quiet", "repo", &folder.to_string_lossy()],
    );
    git(&folder, &["switch", "--quiet", "-c", &s.wt.branch]);
    let settled = s.cancel();
    s.assert_kept(&settled, ".git is not a plain file");
}

#[test]
fn a_worktree_that_the_ledger_did_not_record_is_not_touched() {
    let mut s = Scene::new();
    let other = s.root.join(".worktrees/T1-other");
    let args = ["worktree", "add", "--quiet", "-b", "fleet/r1-T1-other"];
    git(&s.root, &[&args[..], &[&other.to_string_lossy()]].concat());
    let settled = s.cancel();
    s.assert_removed(&settled);
    assert!(other.join("lib.rs").exists());
    git(&s.root, &["rev-parse", "--verify", "fleet/r1-T1-other"]);
}

#[test]
fn a_requeued_task_keeps_its_worktree() {
    let mut s = Scene::new();
    let work = s.folder().join("notes.txt");
    std::fs::write(&work, "idea\n").unwrap();
    s.cancel();
    std::fs::remove_file(&work).unwrap();
    let task = s.task.clone();
    s.store
        .immediate(|tx| {
            let now = tasks::get(tx, &task.task_id)?;
            tasks::requeue_by_operator(tx, &now, "wanted after all")
        })
        .unwrap();
    assert!(s.settle().is_empty());
    assert!(s.folder().exists());
}

fn with_rule_copy(copy: &str) -> Scene {
    let s = Scene::outside_the_project();
    std::fs::create_dir(s.top.join("rules")).unwrap();
    std::fs::write(s.top.join("rules/rust-a.md"), RULE).unwrap();
    worktree_ops::sync_rules_mirror(&Git::new("git"), &s.top.join("rules"), &s.wt);
    let mirrored = s.folder().join(".claude/rules/horch/rust-a.md");
    assert_eq!(std::fs::read_to_string(&mirrored).unwrap(), RULE);
    std::fs::write(&mirrored, copy).unwrap();
    s
}

#[test]
fn a_rule_that_horch_copied_is_no_work_and_a_changed_copy_is() {
    let mut s = with_rule_copy(RULE);
    let settled = s.cancel();
    s.assert_removed(&settled);

    let mut s = with_rule_copy("my own text\n");
    let settled = s.cancel();
    s.assert_kept(&settled, "rust-a.md");
}

#[test]
fn a_drop_of_a_kept_worktree_names_the_command_that_works() {
    let mut s = Scene::new();
    std::fs::write(s.folder().join("notes.txt"), "idea\n").unwrap();
    s.cancel();
    let run = s.task.run_id.clone();
    let git = Git::new("git");
    let refused = drop_worktree(&mut s.store, &git, &run, "T1-feat", "no use", false);
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("abandoned since T-1 was cancelled"), "{why}");
    assert!(why.contains("horch worktree triage apply"), "{why}");
}
