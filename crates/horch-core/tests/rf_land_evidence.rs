#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use horch_core::messaging::broker::{
    self, Claim, Executor, Identity, LedgerExecutor, Reply, Request,
};
use horch_core::messaging::report::Server;
use horch_core::runtime::MapEnv;
use horch_core::taskledger::finish::claim::claim_task;
use horch_core::taskledger::finish::{self, CodexSandbox, FinishReport, Step, Tools};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, StepName, WorktreeMode};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::status;
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const RUN_BRANCH: &str = "fleet/r1";
const EVIDENCE_LIMIT: u64 = 5 * 1024 * 1024;
const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn git(dir: &Path, args: &[&str]) -> String {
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

fn write(dir: &Path, file: &str, body: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn commit(dir: &Path, files: &[&str], body: &str) -> String {
    for file in files {
        write(dir, file, body);
        git(dir, &["add", file]);
    }
    git(dir, &["commit", "--quiet", "-m", &files.join(" ")]);
    git(dir, &["rev-parse", "HEAD"])
}

struct World {
    tmp: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run: Run,
    tools: Tools,
    worker: String,
}

impl World {
    fn new(steps: &[StepName], mode: WorktreeMode) -> World {
        let tmp = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = repo_with_a_run_branch(&top);
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            base_branch: Some("main".into()),
            run_branch: Some(RUN_BRANCH.into()),
            finish_steps: steps.to_vec(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, &root, &new_run))
            .unwrap();
        let worker = claimed(&mut store, &run, mode);
        let tools = tools(&top);
        World {
            tmp,
            root,
            store,
            run,
            tools,
            worker,
        }
    }

    fn with_worktree(steps: &[StepName]) -> (World, PathBuf) {
        let mut w = World::new(steps, WorktreeMode::Worktree);
        let row =
            finish::worktree_new_in(&mut w.store, &w.tools.git, &w.worker, "feat", None).unwrap();
        (w, PathBuf::from(row.path))
    }

    fn top(&self) -> PathBuf {
        self.tmp.path().canonicalize().unwrap()
    }

    fn task_id(&self) -> String {
        workers::get(self.store.conn(), &self.worker)
            .unwrap()
            .task_id
            .unwrap()
    }

    fn finish(&mut self) -> FinishReport {
        finish::finish(&mut self.store, &self.tools, &self.worker).unwrap()
    }

    fn serve(&mut self, exec: Box<dyn Executor>) -> Server {
        let socket = self.top().join("b.sock");
        let identity = Identity {
            worker_id: self.worker.clone(),
        };
        self.tools.broker = Some(broker::Broker::Socket(socket.clone()));
        broker::serve(socket, identity, exec).unwrap()
    }

    fn serve_ledger_broker(&mut self) -> Server {
        let env = MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", "/nonexistent");
        let exec = LedgerExecutor {
            ledger: self.top().join("ledger.sqlite3"),
            git: "git".into(),
            evidence_root: self.tools.evidence_root.clone(),
            hooks: self.top().join("hooks"),
            worktrees: None,
            env: Arc::new(env),
        };
        self.serve(Box::new(exec))
    }

    fn commit_on_run_branch(&self, files: &[&str], body: &str) -> String {
        git(&self.root, &["switch", "--quiet", RUN_BRANCH]);
        let head = commit(&self.root, files, body);
        git(&self.root, &["switch", "--quiet", "main"]);
        head
    }

    fn merge_main_into_the_checked_out_branch(&self) {
        let merge = ["merge", "--quiet", "--no-ff", "-m", "merge main", "main"];
        git(&self.root, &merge);
    }

    fn conflicts(&self) -> Vec<Conflict> {
        self.rows(
            "SELECT run_id, task_id, worker_id, target_branch, target_sha, files_json
             FROM task_conflicts ORDER BY conflict_id",
            |r| {
                let files: String = r.get(5)?;
                Ok(Conflict {
                    ids: [r.get(0)?, r.get(1)?, r.get(2)?],
                    target_branch: r.get(3)?,
                    target_sha: r.get(4)?,
                    files: serde_json::from_str(&files).unwrap(),
                })
            },
        )
    }

    fn conflict(&self, target_sha: &str, files: &[&str]) -> Conflict {
        Conflict {
            ids: [self.run.run_id.clone(), self.task_id(), self.worker.clone()],
            target_branch: RUN_BRANCH.into(),
            target_sha: target_sha.into(),
            files: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    fn changed_files(&self) -> Vec<String> {
        let rows = self.rows(
            "SELECT task_id, worker_id, path FROM task_changed_files ORDER BY path",
            |r| Ok(([r.get(0)?, r.get(1)?], r.get(2)?)),
        );
        let owner = [self.task_id(), self.worker.clone()];
        rows.into_iter()
            .map(|(of, path): ([String; 2], String)| {
                assert_eq!(of, owner, "{path}");
                path
            })
            .collect()
    }

    fn run_files(&self) -> Vec<RunFile> {
        self.rows(
            "SELECT kind, original_path, evidence_path, sha256 FROM run_files
             ORDER BY original_path",
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )
    }

    fn run_file(&self, kind: &str, worktree: &Path, rel: &str, sha256: &str) -> RunFile {
        [
            kind.into(),
            worktree.join(rel).to_string_lossy().into_owned(),
            self.artifact(rel).to_string_lossy().into_owned(),
            sha256.into(),
        ]
    }

    fn artifact(&self, rel: &str) -> PathBuf {
        self.tools
            .evidence_root
            .join(self.task_id())
            .join("artifacts")
            .join(rel)
    }

    fn rows<T>(
        &self,
        sql: &str,
        read: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        let mut stmt = self.store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], read).unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn event_texts(&self, kind: &str) -> Vec<String> {
        status::events(self.store.conn(), "task_id", &self.task_id())
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.text)
            .collect()
    }
}

type RunFile = [String; 4];

#[derive(Debug, PartialEq)]
struct Conflict {
    ids: [String; 3],
    target_branch: String,
    target_sha: String,
    files: Vec<String>,
}

fn repo_with_a_run_branch(top: &Path) -> PathBuf {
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
    commit(&root, &[".gitignore"], "ai_docs/\nscratch/\n");
    commit(&root, &["old.txt"], "a file that the task renames\n");
    git(&root, &["branch", RUN_BRANCH]);
    root
}

fn claimed(store: &mut Store, run: &Run, mode: WorktreeMode) -> String {
    let mut task = NewTask::work("feature", "t.md", "opus");
    task.check_none = true;
    task.worktree_mode = mode;
    let worker = NewWorker {
        run_id: run.run_id.clone(),
        persona: "opus".into(),
        role: Some("opus-1".into()),
        ..Default::default()
    };
    store
        .immediate(|tx| {
            tasks::add(tx, run, &task, Actor::Orchestrator)?;
            let id = workers::insert(tx, &worker)?;
            workers::supervisor_started(tx, &id, 4242, Some(1))?;
            workers::agent_started(tx, &id, 4243, Some(2))?;
            tasks::claim(tx, &id)?;
            Ok(id)
        })
        .unwrap()
}

fn tools(top: &Path) -> Tools {
    Tools {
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
    }
}

fn step<'a>(r: &'a FinishReport, name: &str) -> &'a Step {
    r.steps.iter().find(|s| s.name == name).unwrap()
}

struct ConflictingBroker {
    worktree: PathBuf,
    files: Vec<String>,
}

impl Executor for ConflictingBroker {
    fn claim(&self, identity: &Identity) -> anyhow::Result<Claim> {
        Ok(Claim {
            owner: Some(identity.worker_id.clone()),
            status: "landing".into(),
            worktree: Some(self.worktree.clone()),
        })
    }

    fn run(&self, _: &Identity, _: &Request, _: &Arc<AtomicBool>) -> anyhow::Result<Reply> {
        Ok(Reply {
            ok: true,
            conflict: true,
            files: self.files.clone(),
            ..Reply::default()
        })
    }
}

#[test]
fn a_direct_rebase_conflict_records_the_exact_files_and_aborts_the_rebase() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    let tip = commit(&path, &["z.txt", "dir/a b.txt", "mine.txt"], "task\n");
    let target = w.commit_on_run_branch(&["dir/a b.txt", "z.txt", "theirs.txt"], "other\n");

    let r = w.finish();

    assert_eq!(step(&r, "land").verdict.as_deref(), Some("not landed"));
    let files = ["dir/a b.txt", "z.txt"];
    assert_eq!(w.conflicts(), [w.conflict(&target, &files)]);
    let red = w.event_texts("land_red");
    assert_eq!(red.len(), 1, "{red:?}");
    assert!(
        red[0].ends_with("; conflicts in: dir/a b.txt, z.txt"),
        "{red:?}"
    );
    assert_eq!(git(&path, &["status", "--porcelain"]), "");
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), tip);
    assert_eq!(w.tools.git.rebasing(&path).unwrap(), None);
}

#[test]
fn a_rebase_that_git_refuses_before_any_conflict_records_no_conflict() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit(&path, &["mine.txt"], "task\n");
    w.commit_on_run_branch(&["theirs.txt"], "other\n");
    write(&w.root, ".git/worktrees/T1-feat/index.lock", "");

    let r = w.finish();

    assert_eq!(step(&r, "land").verdict.as_deref(), Some("not landed"));
    assert_eq!(w.conflicts(), []);
}

#[test]
fn a_broker_rebase_conflict_records_the_files_of_the_real_broker() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit(&path, &["z.txt", "a.txt", "mine.txt"], "task\n");
    let target = w.commit_on_run_branch(&["a.txt", "z.txt"], "other\n");
    let _server = w.serve_ledger_broker();

    let r = w.finish();

    assert_eq!(step(&r, "land").verdict.as_deref(), Some("not landed"));
    assert_eq!(w.conflicts(), [w.conflict(&target, &["a.txt", "z.txt"])]);
}

#[test]
fn a_broker_reply_with_unsorted_files_is_recorded_sorted_and_without_repeats() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit(&path, &["mine.txt"], "task\n");
    let target = git(&w.root, &["rev-parse", RUN_BRANCH]);
    let _server = w.serve(Box::new(ConflictingBroker {
        worktree: path,
        files: ["z.txt", "b/c.txt", "z.txt"].map(String::from).to_vec(),
    }));

    w.finish();

    assert_eq!(w.conflicts(), [w.conflict(&target, &["b/c.txt", "z.txt"])]);
    let red = w.event_texts("land_red");
    assert_eq!(red.len(), 1, "{red:?}");
    assert!(red[0].contains("conflicts in: b/c.txt, z.txt;"), "{red:?}");
}

fn commit_own_work_behind_a_merge_from_main(w: &World, path: &Path) {
    commit(path, &["mine.txt", "docs/é.md"], "task\n");
    git(path, &["mv", "old.txt", "new.txt"]);
    git(path, &["commit", "--quiet", "-m", "rename"]);
    w.commit_on_run_branch(&["theirs.txt"], "other\n");
    commit(&w.root, &["main.txt"], "main\n");
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    w.merge_main_into_the_checked_out_branch();
}

const OWN_WORK: [&str; 4] = ["docs/é.md", "mine.txt", "new.txt", "old.txt"];

#[test]
fn a_worktree_land_records_only_the_files_of_its_own_commits() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit_own_work_behind_a_merge_from_main(&w, &path);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert!(
        w.root.join("main.txt").exists(),
        "the merge is on the branch"
    );
    assert_eq!(w.changed_files(), OWN_WORK);
}

#[test]
fn a_broker_land_records_only_the_files_of_its_own_commits() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit_own_work_behind_a_merge_from_main(&w, &path);
    let _server = w.serve_ledger_broker();

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(w.changed_files(), OWN_WORK);
}

#[test]
fn a_second_land_of_a_task_adds_its_files_to_the_first() {
    let (mut w, path) = World::with_worktree(&[StepName::Land]);
    commit(&path, &["first.txt"], "task\n");
    assert!(w.finish().complete);
    commit(&path, &["first.txt", "second.txt"], "more\n");

    assert!(w.finish().complete);

    assert_eq!(w.changed_files(), ["first.txt", "second.txt"]);
}

fn claimed_in_the_shared_checkout() -> World {
    let mut w = World::new(&[StepName::Land], WorktreeMode::Shared);
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    claim_task(
        &mut w.store,
        &w.tools.git,
        &w.tools.evidence_root,
        &w.worker,
    )
    .unwrap();
    w
}

#[test]
fn a_shared_checkout_land_pushes_the_run_branch_with_the_git_of_a_parent() {
    let mut w = claimed_in_the_shared_checkout();
    let remote = w.top().join("remote.git");
    let remote_path = remote.to_string_lossy().into_owned();
    git(&w.root, &["init", "--quiet", "--bare", &remote_path]);
    git(&w.root, &["remote", "add", "origin", &remote_path]);
    let set_remote = "UPDATE runs SET remote = 'origin'";
    w.store.conn().execute(set_remote, []).unwrap();
    let env = MapEnv::default()
        .with("PATH", &std::env::var("PATH").unwrap())
        .with("HOME", "/nonexistent");
    let hooks = w.top().join("hooks");
    w.tools.git = Git::hardened("git", &w.root, &hooks, &env, Default::default()).unwrap();
    let head = commit(&w.root, &["work.txt"], "task\n");

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(git(&remote, &["rev-parse", RUN_BRANCH]), head);
}

#[test]
fn a_shared_checkout_land_leaves_out_the_files_of_a_merge_from_main() {
    let mut w = claimed_in_the_shared_checkout();
    commit(&w.root, &["before.txt"], "task\n");
    git(&w.root, &["switch", "--quiet", "main"]);
    commit(&w.root, &["main.txt"], "main\n");
    git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
    w.merge_main_into_the_checked_out_branch();
    commit(&w.root, &["after.txt"], "task\n");

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(w.changed_files(), ["after.txt", "before.txt"]);
}

fn write_ignored_outputs(path: &Path) {
    write(path, "ai_docs/report.md", "abc");
    write(path, "ai_docs/data/rows.json", "abc");
    write(path, "ai_docs/node_modules/x/readme.md", "cache");
    write(path, "ai_docs/target/debug/out.md", "cache");
    write(path, "scratch/notes.md", "outside ai_docs");
    std::os::unix::fs::symlink("report.md", path.join("ai_docs/link.md")).unwrap();
    std::fs::File::create(path.join("ai_docs/huge.bin"))
        .unwrap()
        .set_len(EVIDENCE_LIMIT + 1)
        .unwrap();
}

fn assert_outputs_outlive_the_worktree(w: &World, path: &Path) {
    assert!(!path.exists(), "cleanup removed the worktree");
    assert_eq!(
        w.run_files(),
        [
            w.run_file("other", path, "ai_docs/data/rows.json", ABC_SHA256),
            w.run_file("report", path, "ai_docs/report.md", ABC_SHA256),
        ]
    );
    for rel in ["ai_docs/data/rows.json", "ai_docs/report.md"] {
        assert_eq!(std::fs::read(w.artifact(rel)).unwrap(), b"abc", "{rel}");
    }
    assert!(!w.artifact("ai_docs/huge.bin").exists());
    let notes = w.event_texts("progress");
    assert!(
        notes.iter().any(|t| t.contains("ai_docs/huge.bin")),
        "the ledger names the file that is lost: {notes:?}"
    );
}

#[test]
fn cleanup_keeps_the_ignored_ai_docs_files_of_a_landed_worktree() {
    let (mut w, path) = World::with_worktree(&[StepName::Land, StepName::Cleanup]);
    commit(&path, &["mine.txt"], "task\n");
    write_ignored_outputs(&path);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_outputs_outlive_the_worktree(&w, &path);
}

#[test]
fn cleanup_keeps_the_ignored_ai_docs_files_of_a_worktree_with_no_commits() {
    let (mut w, path) = World::with_worktree(&[StepName::Land, StepName::Cleanup]);
    write_ignored_outputs(&path);

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "land").status, "not_applicable");
    assert_outputs_outlive_the_worktree(&w, &path);
}

#[test]
fn cleanup_by_the_broker_keeps_the_ignored_ai_docs_files() {
    for commits in [false, true] {
        let (mut w, path) = World::with_worktree(&[StepName::Land, StepName::Cleanup]);
        if commits {
            commit(&path, &["mine.txt"], "task\n");
        }
        write_ignored_outputs(&path);
        let _server = w.serve_ledger_broker();

        let r = w.finish();

        assert!(r.complete, "commits: {commits}: {r:?}");
        assert_outputs_outlive_the_worktree(&w, &path);
    }
}

#[test]
fn cleanup_still_refuses_uncommitted_work_beside_ignored_ai_docs_files() {
    for (file, body) in [("old.txt", "changed\n"), ("new.rs", "untracked\n")] {
        let (mut w, path) = World::with_worktree(&[StepName::Cleanup]);
        write(&path, "ai_docs/report.md", "abc");
        write(&path, file, body);

        let r = w.finish();

        assert_eq!(r.stopped_at.as_deref(), Some("cleanup"), "{file}: {r:?}");
        assert_eq!(std::fs::read_to_string(path.join(file)).unwrap(), body);
        assert!(path.join("ai_docs/report.md").exists(), "{file}");
    }
}

#[test]
fn a_cleanup_that_runs_again_records_each_output_once_with_its_last_text() {
    let (mut w, path) = World::with_worktree(&[StepName::Cleanup]);
    write(&path, "ai_docs/report.md", "draft");
    write(&path, "new.rs", "untracked\n");
    assert!(!w.finish().complete);
    write(&path, "ai_docs/report.md", "abc");
    std::fs::remove_file(path.join("new.rs")).unwrap();

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(
        w.run_files(),
        [w.run_file("report", &path, "ai_docs/report.md", ABC_SHA256)]
    );
}

#[test]
fn cleanup_keeps_the_worktree_when_an_output_cannot_be_archived() {
    let (mut w, path) = World::with_worktree(&[StepName::Cleanup]);
    write(&path, "ai_docs/report.md", "abc");
    let task_evidence = w.tools.evidence_root.join(w.task_id());
    write(&task_evidence, "artifacts", "a file, not a folder");

    let r = w.finish();

    assert_eq!(r.stopped_at.as_deref(), Some("cleanup"), "{r:?}");
    assert!(path.join("ai_docs/report.md").exists());
}
