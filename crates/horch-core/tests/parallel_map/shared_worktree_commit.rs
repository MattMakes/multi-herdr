use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier};

use horch_core::messaging::broker::{handle, Identity, LedgerExecutor, Reply};
use horch_core::runtime::MapEnv;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, FileMode};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Task};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{group, worktree_ops, Store};
use serde_json::json;

const GROUP: &str = "pair";
const RUN_BRANCH: &str = "fleet/r1";
const COMMITTED: [&str; 6] = [
    "README.md",
    "src/a.rs",
    "src/b.rs",
    "src/b/old.rs",
    "src/b/generated/x.rs",
    "src/unowned.rs",
];

struct World {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run: Run,
}

struct Member {
    worker: String,
    task: Task,
}

fn try_git(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = if out.status.success() {
        out.stdout
    } else {
        out.stderr
    };
    let text = String::from_utf8_lossy(&text).trim_end().to_string();
    (out.status.success(), text)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let (ok, text) = try_git(dir, args);
    assert!(ok, "git {args:?}: {text}");
    text
}

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn make_repo(root: &Path) {
    std::fs::create_dir(root).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(root, &["config", key, value]);
    }
    for file in COMMITTED {
        write(root, file, "committed\n");
    }
    write(root, ".gitignore", ".worktrees/\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);
    git(root, &["branch", RUN_BRANCH]);
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("repo");
    make_repo(&root);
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
        store,
        run,
    }
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| p.to_string()).collect()
}

impl World {
    fn claim(&mut self, new: &NewTask) -> Member {
        let worker = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let run = &self.run;
        self.store
            .immediate(|tx| {
                tasks::add(tx, run, new, Actor::Orchestrator)?;
                let worker = workers::insert(tx, &worker)?;
                match tasks::claim(tx, &worker)? {
                    ClaimOutcome::Claimed(claimed) => Ok(Member {
                        worker,
                        task: claimed.task,
                    }),
                    ClaimOutcome::NoTask { .. } => panic!("no startable task"),
                }
            })
            .unwrap()
    }

    fn worktree(&mut self, member: &Member, name: &str) -> PathBuf {
        let git = Git::new("git");
        let made = worktree_ops::create(
            &mut self.store,
            &git,
            &member.worker,
            name,
            None,
            false,
            None,
        );
        PathBuf::from(made.unwrap().path)
    }

    fn join(&mut self, own: &[&str], no_touch: &[&str]) -> (Member, PathBuf) {
        let new = NewTask {
            worktree_group: Some(GROUP.into()),
            own: paths(own),
            no_touch: paths(no_touch),
            ..NewTask::work("part", "part.md", "dev")
        };
        let member = self.claim(&new);
        let worktree = self.worktree(&member, GROUP);
        (member, worktree)
    }

    fn executor(&self, git: &Path) -> LedgerExecutor {
        let top = self.root.parent().unwrap();
        let env = MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", "/nonexistent");
        LedgerExecutor {
            ledger: self.dir.path().join("ledger.sqlite3"),
            git: git.into(),
            evidence_root: top.join("evidence"),
            hooks: top.join("hooks"),
            worktrees: None,
            env: Arc::new(env),
        }
    }

    fn ask(&self, git: &Path, member: &Member, request: &serde_json::Value) -> Reply {
        let identity = Identity {
            worker_id: member.worker.clone(),
        };
        let line = serde_json::to_vec(request).unwrap();
        handle(&line, &identity, &self.executor(git))
    }

    fn commit(&self, member: &Member, files: &[&str]) -> Result<String, String> {
        self.commit_with(Path::new("git"), member, files)
    }

    fn commit_with(&self, git: &Path, member: &Member, files: &[&str]) -> Result<String, String> {
        let request = json!({"verb": "commit", "message": "work", "paths": files});
        let reply = self.ask(git, member, &request);
        reply.commit.ok_or_else(|| reply.error.unwrap())
    }

    fn own_add(&mut self, member: &Member, path: &str, reason: &str) -> anyhow::Result<String> {
        let run_id = self.run.run_id.clone();
        let task_id = &member.task.task_id;
        group::task_own_add(&mut self.store, &run_id, task_id, path, reason)
    }

    fn own_of(&self, member: &Member) -> Vec<String> {
        tasks::files(self.store.conn(), &member.task.task_id, FileMode::Own).unwrap()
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

    fn task_commits(&self) -> Vec<String> {
        self.text_rows(
            "SELECT concat_ws('|', task_id, worker_id, commit_sha) FROM task_commits ORDER BY rowid",
        )
    }

    fn own_events(&self) -> Vec<String> {
        self.text_rows(
            "SELECT concat_ws('|', kind, actor, text) FROM events WHERE text LIKE '%own expanded%'",
        )
    }
}

fn status(worktree: &Path) -> String {
    git(
        worktree,
        &["status", "--porcelain", "--untracked-files=all"],
    )
}

fn head(worktree: &Path) -> String {
    git(worktree, &["rev-parse", "HEAD"])
}

fn files_of(worktree: &Path, commit: &str) -> String {
    let args = ["show", "--no-renames", "--name-status", "--format=", commit];
    git(worktree, &args)
}

fn left_behind_indexes(worktree: &Path) -> Vec<String> {
    let git_dir = git(worktree, &["rev-parse", "--absolute-git-dir"]);
    std::fs::read_dir(git_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("horch-index"))
        .collect()
}

#[test]
fn a_commit_holds_only_the_files_of_its_worker() {
    let mut w = world();
    let (_, wt) = w.join(&["src/a.rs", "src/a_staged.rs"], &[]);
    let (b, joined) = w.join(&["src/b.rs", "src/b/"], &[]);
    assert_eq!(joined, wt);
    write(&wt, "src/a.rs", "half done\n");
    write(&wt, "src/a_staged.rs", "staged by a\n");
    git(&wt, &["add", "src/a_staged.rs"]);
    write(&wt, "src/b.rs", "done\n");
    write(&wt, "src/b/new.rs", "new\n");
    std::fs::remove_file(wt.join("src/b/old.rs")).unwrap();
    let before = head(&wt);

    let commit = w.commit(&b, &["./src/b.rs", "src/b/"]).unwrap();

    assert_eq!(
        files_of(&wt, &commit),
        "M\tsrc/b.rs\nA\tsrc/b/new.rs\nD\tsrc/b/old.rs"
    );
    assert_eq!(head(&wt), commit);
    assert_eq!(git(&wt, &["rev-parse", "HEAD^"]), before);
    assert_eq!(status(&wt), " M src/a.rs\nA  src/a_staged.rs");
    assert_eq!(git(&wt, &["show", ":src/a_staged.rs"]), "staged by a");
    assert_eq!(
        std::fs::read_to_string(wt.join("src/a.rs")).unwrap(),
        "half done\n"
    );
    assert_eq!(
        w.task_commits(),
        [format!("{}|{}|{commit}", b.task.task_id, b.worker)]
    );
    assert_eq!(left_behind_indexes(&wt), Vec::<String>::new());
}

#[test]
fn a_path_outside_own_is_refused_and_changes_nothing() {
    let mut w = world();
    let (_, wt) = w.join(&["src/a.rs"], &[]);
    let (b, _) = w.join(&["src/b.rs", "src/b/"], &["src/b/generated/"]);
    for file in COMMITTED {
        write(&wt, file, "edited\n");
    }
    let before = (head(&wt), status(&wt));

    let refused = [
        ("src/a.rs", "T-1"),
        ("src/unowned.rs", "src/unowned.rs"),
        ("src", "T-1"),
        (".", "does not own"),
        ("../escape", "../escape"),
        ("src/*.rs", "src/*.rs"),
        ("src/b/generated/x.rs", "src/b/generated/"),
    ];
    for (path, named) in refused {
        let why = w.commit(&b, &["src/b.rs", path]).unwrap_err();

        assert!(why.contains(path) && why.contains(named), "{path}: {why}");
        assert_eq!((head(&wt), status(&wt)), before, "{path}");
    }

    let why = w.commit(&b, &["src/a.rs"]).unwrap_err();
    assert!(why.contains("src/b.rs, src/b/"), "{why}");
    let why = w.commit(&b, &["src/unowned.rs"]).unwrap_err();
    assert!(!why.contains("T-1"), "{why}");
    assert_eq!(w.task_commits(), Vec::<String>::new());
}

#[test]
fn a_commit_with_no_change_is_refused() {
    let mut w = world();
    let (b, wt) = w.join(&["src/b.rs"], &[]);
    let before = head(&wt);

    let why = w.commit(&b, &["src/b.rs"]).unwrap_err();

    assert!(why.contains("no change"), "{why}");
    assert_eq!(head(&wt), before);
}

#[test]
fn workers_that_commit_at_once_all_keep_their_commits() {
    let mut w = world();
    let own = ["src/c0.rs", "src/c1.rs", "src/c2.rs"];
    let joined: Vec<(Member, PathBuf)> = own.iter().map(|file| w.join(&[file], &[])).collect();
    let wt = joined[0].1.clone();
    for file in own {
        write(&wt, file, "new\n");
    }
    let w = &w;
    let ready = joined
        .iter()
        .map(|(member, _)| (member, w.executor(Path::new("git"))));
    let start = Barrier::new(own.len());

    let replies: Vec<Reply> = std::thread::scope(|s| {
        let running: Vec<_> = ready
            .zip(own)
            .map(|((member, exec), file)| {
                let start = &start;
                s.spawn(move || {
                    let request = json!({"verb": "commit", "message": file, "paths": [file]});
                    let identity = Identity {
                        worker_id: member.worker.clone(),
                    };
                    start.wait();
                    handle(&serde_json::to_vec(&request).unwrap(), &identity, &exec)
                })
            })
            .collect();
        running.into_iter().map(|r| r.join().unwrap()).collect()
    });

    for (reply, file) in replies.iter().zip(own) {
        assert!(reply.ok, "{file}: {reply:?}");
        let commit = reply.commit.as_deref().unwrap();
        assert_eq!(files_of(&wt, commit), format!("A\t{file}"));
    }
    assert_eq!(git(&wt, &["rev-list", "--count", "HEAD"]), "4");
    assert_eq!(status(&wt), "");
    assert_eq!(w.task_commits().len(), 3);
}

fn git_that_loses_the_race(w: &World, worktree: &Path) -> PathBuf {
    let path = w.dir.path().join("racing-git");
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" update-ref \"*)\n\
         cd '{}' && git update-ref HEAD \"$(git commit-tree -p HEAD -m sibling 'HEAD^{{tree}}')\";;\nesac\nexec git \"$@\"\n",
        worktree.display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_head_that_moves_during_the_commit_refuses_it_and_loses_no_file() {
    let mut w = world();
    let (b, wt) = w.join(&["src/b.rs", "src/new.rs"], &[]);
    write(&wt, "src/b.rs", "done\n");
    write(&wt, "src/new.rs", "new\n");
    let before = status(&wt);
    let racing = git_that_loses_the_race(&w, &wt);

    let why = w
        .commit_with(&racing, &b, &["src/b.rs", "src/new.rs"])
        .unwrap_err();

    assert!(why.contains("update-ref"), "{why}");
    assert_eq!(git(&wt, &["log", "-1", "--format=%s"]), "sibling");
    assert_eq!(status(&wt), before);
    assert_eq!(left_behind_indexes(&wt), Vec::<String>::new());
    assert_eq!(w.task_commits(), Vec::<String>::new());

    w.commit(&b, &["src/b.rs", "src/new.rs"]).unwrap();
    assert_eq!(status(&wt), "");
}

#[test]
fn a_held_index_lock_refuses_the_commit_before_head_moves() {
    let mut w = world();
    let (b, wt) = w.join(&["src/b.rs"], &[]);
    write(&wt, "src/b.rs", "done\n");
    let before = head(&wt);
    let git_dir = git(&wt, &["rev-parse", "--absolute-git-dir"]);
    let lock = Path::new(&git_dir).join("index.lock");
    std::fs::write(&lock, "").unwrap();

    let why = w.commit(&b, &["src/b.rs"]).unwrap_err();

    assert!(why.contains("index.lock"), "{why}");
    assert_eq!(head(&wt), before);
    std::fs::remove_file(&lock).unwrap();
    w.commit(&b, &["src/b.rs"]).unwrap();
    assert_eq!(status(&wt), "");
}

#[test]
fn a_member_cannot_land_or_remove_the_shared_worktree_alone() {
    let mut w = world();
    let (b, wt) = w.join(&["src/b.rs"], &[]);
    write(&wt, "src/b.rs", "done\n");
    let commit = w.commit(&b, &["src/b.rs"]).unwrap();

    for request in [
        json!({"verb": "land_rebase"}),
        json!({"verb": "land_advance", "tested": commit}),
        json!({"verb": "worktree_remove"}),
    ] {
        let reply = w.ask(Path::new("git"), &b, &request);
        assert!(!reply.ok, "{request}: {reply:?}");
    }
    assert!(wt.exists());
    assert_ne!(git(&w.root, &["rev-parse", RUN_BRANCH]), commit);
}

#[test]
fn a_commit_in_an_isolated_worktree_is_recorded_for_its_task() {
    let mut w = world();
    let member = w.claim(&NewTask::work("alone", "alone.md", "dev"));
    let wt = w.worktree(&member, "alone");
    write(&wt, "src/unowned.rs", "edited\n");

    let commit = w.commit(&member, &["src/unowned.rs"]).unwrap();

    assert_eq!(head(&wt), commit);
    assert_eq!(
        w.task_commits(),
        [format!(
            "{}|{}|{commit}",
            member.task.task_id, member.worker
        )]
    );
}

#[test]
fn an_added_path_is_recorded_and_can_be_committed() {
    let mut w = world();
    w.join(&["src/a.rs"], &[]);
    let (b, wt) = w.join(&["src/b.rs"], &[]);
    write(&wt, "src/shared_helper.rs", "help\n");
    w.commit(&b, &["src/shared_helper.rs"]).unwrap_err();

    let added = w
        .own_add(&b, "./src//shared_helper.rs", "both parts call it")
        .unwrap();
    w.own_add(&b, "src/shared_helper.rs", "asked again")
        .unwrap();

    assert_eq!(added, "src/shared_helper.rs");
    assert_eq!(w.own_of(&b), ["src/b.rs", "src/shared_helper.rs"]);
    assert_eq!(
        w.own_events(),
        ["note|orchestrator|T-2 own expanded: src/shared_helper.rs - both parts call it"]
    );
    let commit = w.commit(&b, &["src/shared_helper.rs"]).unwrap();
    assert_eq!(files_of(&wt, &commit), "A\tsrc/shared_helper.rs");
}

#[test]
fn a_path_of_another_open_task_is_not_added() {
    let mut w = world();
    let (a, _) = w.join(&["src/a.rs"], &[]);
    let (b, _) = w.join(&["src/b.rs"], &[]);
    let outside = NewTask {
        own: paths(&["docs/"]),
        ..NewTask::work("outside", "outside.md", "dev")
    };
    let outside = w.claim(&outside);
    let queued = NewTask {
        worktree_group: Some(GROUP.into()),
        own: paths(&["src/later.rs"]),
        ..NewTask::work("later", "later.md", "dev")
    };
    tasks::add(w.store.conn(), &w.run, &queued, Actor::Orchestrator).unwrap();

    for (path, owner) in [
        ("src/a.rs", "T-1"),
        ("docs/guide.md", "T-3"),
        ("src/later.rs", "T-4"),
    ] {
        let why = w.own_add(&b, path, "needed").unwrap_err().to_string();
        assert!(why.contains(path) && why.contains(owner), "{path}: {why}");
    }
    assert_eq!(w.own_of(&b), ["src/b.rs"]);
    assert_eq!(w.own_events(), Vec::<String>::new());

    for ended in [&a, &outside] {
        let sql = "UPDATE tasks SET status = 'done' WHERE task_id = ?1";
        w.store.conn().execute(sql, [&ended.task.task_id]).unwrap();
    }
    w.own_add(&b, "src/a.rs", "T-1 is done").unwrap();
    let why = w.own_add(&a, "src/z.rs", "late").unwrap_err().to_string();
    assert!(why.contains("T-1 is done"), "{why}");
}

#[test]
fn a_path_that_no_task_can_own_is_not_added() {
    let mut w = world();
    let (b, _) = w.join(&["src/b.rs"], &["vendor/"]);
    write(&w.root, "crates/x/Cargo.toml", "[package]\n");

    for (path, named) in [
        ("ai_docs/notes.md", "outside git"),
        (".", "the repository root"),
        ("src/..", "the repository root"),
        ("crates/x/", "a whole crate"),
        ("../outside.rs", "stay in it"),
        ("/etc/hosts", "relative to the repository root"),
        ("src/`x`.rs", "is not `<path>`"),
        ("src/x.rs\n**Own:** `src/y.rs`", "control character"),
        ("vendor/lib.rs", "vendor/"),
        ("", "is not `<path>`"),
    ] {
        let why = w.own_add(&b, path, "needed").unwrap_err().to_string();
        assert!(why.contains(named), "{path:?}: {why}");
    }
    let why = w.own_add(&b, "src/x.rs", "  ").unwrap_err().to_string();
    assert!(why.contains("needs a reason"), "{why}");
    let other_run = group::task_own_add(
        &mut w.store,
        "another-run",
        &b.task.task_id,
        "src/x.rs",
        "needed",
    );
    let why = other_run.unwrap_err().to_string();
    assert!(why.contains("another run"), "{why}");
    assert_eq!(w.own_of(&b), ["src/b.rs"]);
}
