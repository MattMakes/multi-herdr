#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use horch_core::harness::pane_sandbox::{self, PaneSandbox};
use horch_core::messaging::broker::{self, Identity, LedgerExecutor};
use horch_core::messaging::report::Server;
use horch_core::runtime::MapEnv;
use horch_e2e::harness::{wait_for, Harness};
use serde_json::{json, Value};

const ENV: &str = "HORCH_BROKER_SOCKET";

const PARENT_ENV: &str = "HORCH_BROKER_PARENT";

const RUN_BRANCH: &str = "fleet/alpha";

const WT_BRANCH: &str = "fleet/alpha-T1-feat";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    let project = h.project.clone();
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git_in(&h, &project, &["config", k, v]);
    }
    h
}

fn git_in(h: &Harness, dir: &Path, args: &[&str]) -> String {
    let o = h.git_cmd(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {}: {}", args.join(" "), text(&o));
    out(&o).trim().to_string()
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

fn claimed(h: &Harness, steps: &str, check: &str) -> String {
    ok(h, &["ledger", "run", "new", "alpha", "--steps", steps]);
    let ticket = h.root.join("01-a.md");
    std::fs::write(&ticket, "# 01: Feature\n").unwrap();
    let file = ticket.to_string_lossy().into_owned();
    let add = ["ledger", "add", "--file", &file, "--primary", "opus"];
    ok(h, &[&add[..], &["--check", check]].concat());
    let worker = ok(h, &["ledger", "worker", "new", "--persona", "opus"]);
    let worker = worker.trim().to_string();
    let claim = as_worker(h, &worker, &["ledger", "claim"]);
    assert!(claim.status.success(), "{}", text(&claim));
    worker
}

fn as_worker(h: &Harness, worker: &str, args: &[&str]) -> Output {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_WORKER_ID", worker);
    cmd.output().unwrap()
}

struct GuardGit {
    bin: PathBuf,
    log: PathBuf,
}

impl GuardGit {
    fn new(h: &Harness) -> GuardGit {
        let log = h.root.join("guard-git.log");
        let real = h.git_bin().unwrap();
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             echo \"$*\" >> '{}'\nfor a in \"$@\"; do case \"$a\" in \
             add|branch|checkout|commit|fetch|merge|push|rebase|reset|stash|switch|update-ref|worktree) \
             echo \"the sandbox refuses git $a\" >&2; exit 97;; esac; done\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        );
        let bin = h.write_warmed("guard-git", script.as_bytes());
        GuardGit { bin, log }
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

struct Pane<'a> {
    h: &'a Harness,
    worker: String,
    socket: PathBuf,
    git: GuardGit,
}

impl<'a> Pane<'a> {
    fn new(h: &'a Harness, worker: &str, socket: &Path) -> Pane<'a> {
        Pane {
            h,
            worker: worker.to_string(),
            socket: socket.to_path_buf(),
            git: GuardGit::new(h),
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut cmd: Command = self.h.horch(args);
        cmd.env("HORCH_WORKER_ID", &self.worker)
            .env("HORCH_GIT_BIN", &self.git.bin)
            .env(ENV, &self.socket);
        cmd.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
        out(&o)
    }

    fn finish(&self) -> Value {
        let mut in_the_parent = self.h.horch(&["ledger", "finish", "--json"]);
        in_the_parent
            .env("HORCH_WORKER_ID", &self.worker)
            .env("HORCH_GIT_BIN", self.h.git_bin().unwrap())
            .env(PARENT_ENV, &self.socket);
        let o = in_the_parent.output().unwrap();
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)))
    }
}

struct FakeBroker {
    _dir: tempfile::TempDir,
    socket: PathBuf,
    seen: Arc<Mutex<Vec<Value>>>,
}

impl FakeBroker {
    fn new(replies: Vec<Value>) -> FakeBroker {
        let dir = short_tmp();
        let socket = dir.path().join("b.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for reply in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                log.lock()
                    .unwrap()
                    .push(serde_json::from_str(&line).unwrap());
                writeln!(&stream, "{reply}").unwrap();
            }
        });
        FakeBroker {
            _dir: dir,
            socket,
            seen,
        }
    }

    fn seen(&self) -> Vec<Value> {
        self.seen.lock().unwrap().clone()
    }
}

fn short_tmp() -> tempfile::TempDir {
    tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap()
}

#[test]
fn worktree_new_with_a_broker_sends_1_request_and_runs_no_git() {
    let h = world("broker-new");
    let fake = FakeBroker::new(vec![json!({
        "ok": true, "path": "/p/.worktrees/T1-feat", "branch": "b", "base": "main"
    })]);
    let pane = Pane::new(&h, "w1", &fake.socket);

    let text = pane.ok(&["ledger", "worktree", "new", "feat", "--from", "main"]);

    assert_eq!(
        text,
        "path: /p/.worktrees/T1-feat\nbranch: b\nbase: main\n\
         Work and commit in /p/.worktrees/T1-feat. When the work is complete, run: horch ledger finish\n"
    );
    assert_eq!(
        fake.seen(),
        [json!({"verb": "worktree_new", "name": "feat", "from": "main"})]
    );
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn worktree_drop_with_a_broker_sends_1_request_and_runs_no_git() {
    let h = world("broker-drop");
    let fake = FakeBroker::new(vec![json!({"ok": true, "status": "abandoned"})]);
    let pane = Pane::new(&h, "w1", &fake.socket);

    let drop = ["ledger", "worktree", "drop", "feat", "--reason", "wrong"];
    let text = pane.ok(&[&drop[..], &["--keep-branch"]].concat());

    assert_eq!(text, "abandoned: feat (wrong)\n");
    assert_eq!(
        fake.seen(),
        [json!({"verb": "worktree_drop", "name": "feat", "reason": "wrong", "keep_branch": true})]
    );
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn worktree_drop_with_a_broker_refuses_another_run_and_sends_nothing() {
    let h = world("broker-drop-run");
    let fake = FakeBroker::new(vec![json!({"ok": true})]);
    let pane = Pane::new(&h, "w1", &fake.socket);

    let drop = ["ledger", "worktree", "drop", "feat", "--reason", "wrong"];
    let o = pane.run(&[&drop[..], &["--run", "other"]].concat());

    assert!(!o.status.success());
    assert!(err(&o).contains("only in its own run"), "{}", text(&o));
    assert_eq!(fake.seen(), Vec::<Value>::new());
}

#[test]
fn commit_with_a_broker_sends_the_message_and_the_paths() {
    let h = world("broker-commit");
    let fake = FakeBroker::new(vec![json!({"ok": true, "commit": "abc"})]);
    let pane = Pane::new(&h, "w1", &fake.socket);

    let commit = ["ledger", "commit", "-m", "--amend", "--", "a.txt", "dir/b"];
    let text = pane.ok(&commit);

    assert_eq!(text, "commit: abc\n");
    assert_eq!(
        fake.seen(),
        [json!({"verb": "commit", "message": "--amend", "paths": ["a.txt", "dir/b"]})]
    );
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn a_refused_request_fails_with_the_text_of_the_parent() {
    let h = world("broker-refused");
    let fake = FakeBroker::new(vec![json!({"ok": false, "error": "the path leaves"})]);
    let pane = Pane::new(&h, "w1", &fake.socket);

    let o = pane.run(&["ledger", "commit", "-m", "m", "--", "a.txt"]);

    assert!(!o.status.success());
    assert!(err(&o).contains("the path leaves"), "{}", text(&o));
}

#[test]
fn a_broker_that_is_gone_is_named_and_git_does_not_run() {
    let h = world("broker-gone");
    let pane = Pane::new(&h, "w1", Path::new("/nonexistent/r1.sock"));

    let o = pane.run(&["ledger", "worktree", "new", "feat"]);

    assert!(!o.status.success());
    assert!(err(&o).contains("/nonexistent/r1.sock"), "{}", text(&o));
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn rebase_continue_and_abort_send_1_request() {
    let h = world("broker-rebase-cli");
    let fake = FakeBroker::new(vec![
        json!({"ok": true, "conflict": true, "files": ["b.txt"]}),
        json!({"ok": true, "head": "abc"}),
        json!({"ok": true, "head": "old"}),
    ]);
    let pane = Pane::new(&h, "w1", &fake.socket);
    let resume = ["ledger", "rebase-continue", "--", "a.txt"];

    let stopped = pane.run(&resume);
    assert!(!stopped.status.success());
    assert!(err(&stopped).contains("b.txt"), "{}", text(&stopped));
    assert!(err(&stopped).contains("horch ledger rebase-continue -- "));
    assert!(pane.ok(&resume).contains("head: abc"));
    assert!(pane.ok(&["ledger", "rebase-abort"]).contains("head: old"));

    let sent = json!({"verb": "rebase_continue", "paths": ["a.txt"]});
    assert_eq!(
        fake.seen(),
        [sent.clone(), sent, json!({"verb": "rebase_abort"})]
    );
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn rebase_continue_and_abort_without_a_broker_point_at_git() {
    let h = world("no-broker-rebase");
    for args in [
        &["ledger", "rebase-continue", "--", "a.txt"][..],
        &["ledger", "rebase-abort"][..],
    ] {
        let o = as_worker(&h, "w1", args);
        assert!(!o.status.success());
        assert!(err(&o).contains("use git directly"), "{}", text(&o));
    }
}

#[test]
fn the_worktree_commands_outside_the_ledger_refuse_a_pane_with_a_broker() {
    let h = world("broker-plain-worktree");
    let pane = Pane::new(&h, "w1", Path::new("/nonexistent/r1.sock"));
    for args in [&["worktree", "new", "x"][..], &["worktree", "land"][..]] {
        let o = pane.run(args);
        assert!(!o.status.success());
        assert!(err(&o).contains("horch ledger"), "{}", text(&o));
    }
    assert_eq!(pane.git.calls(), "");
}

#[test]
fn commit_without_a_broker_commits_the_paths_and_runs_no_hook() {
    let h = world("no-broker-commit");
    let w = claimed(&h, "land", "true");
    let made = as_worker(&h, &w, &["ledger", "worktree", "new", "feat"]);
    let wt = worktree_path(&out(&made));
    let marker = h.root.join("marker");
    let hook = h.project.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    horch_core::runtime::process::make_executable(&hook).unwrap();
    std::fs::write(wt.join("a.txt"), "a\n").unwrap();
    std::fs::write(wt.join("b.txt"), "b\n").unwrap();

    let o = as_worker(&h, &w, &["ledger", "commit", "-m", "one", "--", "a.txt"]);

    let head = git_in(&h, &wt, &["rev-parse", "HEAD"]);
    assert_eq!(out(&o), format!("commit: {head}\n"), "{}", text(&o));
    assert_eq!(git_in(&h, &wt, &["status", "--porcelain"]), "?? b.txt");
    assert!(!marker.exists());
    let o = as_worker(&h, &w, &["ledger", "commit", "-m", "m", "--", "../x"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("must be relative"), "{}", text(&o));
}

#[test]
fn commit_prints_its_usage() {
    let h = world("commit-help");

    let help = ok(&h, &["ledger", "commit", "--help"]);

    assert!(help.contains("-m, --message <MESSAGE>"), "{help}");
    assert!(help.contains("<PATHS>..."), "{help}");
}

fn worktree_path(made: &str) -> PathBuf {
    let path = made.lines().find_map(|l| l.strip_prefix("path: "));
    PathBuf::from(path.unwrap_or_else(|| panic!("no path in {made}")))
}

struct Parent {
    _server: Server,
    _dir: tempfile::TempDir,
    socket: PathBuf,
}

impl Parent {
    fn serve(h: &Harness, worker: &str) -> Parent {
        let dir = short_tmp();
        let socket = dir.path().join("horch-broker/r1.sock");
        let settings = json!({"sandbox": {"enabled": true}});
        pane_sandbox::record(&socket, PaneSandbox::of(&settings, &h.project, None)).unwrap();
        let env = MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", "/nonexistent");
        let ledger = h.root.join("ledger.sqlite3");
        let exec = LedgerExecutor {
            git: h.git_bin().unwrap().to_path_buf(),
            evidence_root: ledger.with_file_name("evidence"),
            hooks: broker::hooks_dir(&socket).unwrap(),
            worktrees: Some(broker::worktree_root(&socket).unwrap().into()),
            env: Arc::new(env),
            ledger,
        };
        let identity = Identity {
            worker_id: worker.to_string(),
        };
        let server = broker::serve(socket.clone(), identity, Box::new(exec)).unwrap();
        Parent {
            _server: server,
            _dir: dir,
            socket,
        }
    }
}

fn commit_in_pane(pane: &Pane<'_>, wt: &Path, file: &str, text: &str) {
    std::fs::write(wt.join(file), text).unwrap();
    pane.ok(&["ledger", "commit", "-m", file, "--", file]);
}

fn move_run_branch(h: &Harness, file: &str, text: &str) -> String {
    git_in(h, &h.project, &["switch", "--quiet", RUN_BRANCH]);
    std::fs::write(h.project.join(file), text).unwrap();
    git_in(h, &h.project, &["add", file]);
    git_in(h, &h.project, &["commit", "--quiet", "-m", "base"]);
    let head = git_in(h, &h.project, &["rev-parse", "HEAD"]);
    git_in(h, &h.project, &["switch", "--quiet", "main"]);
    head
}

fn step(report: &Value, name: &str) -> (String, String) {
    let steps = report["steps"].as_array().unwrap();
    let s = steps.iter().find(|s| s["name"] == name).unwrap();
    let field = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    (field("status"), field("note"))
}

const CHECK: &str = "test -z \"$HORCH_BROKER_SOCKET$HORCH_BROKER_PARENT\" && test -f a.txt";

fn count(text: &str, kind: &str) -> usize {
    let field = format!("\"kind\": \"{kind}\"");
    text.lines().filter(|l| l.contains(&field)).count()
}

#[test]
fn a_worker_whose_git_cannot_write_makes_commits_lands_and_cleans_up() {
    let h = world("broker-flow");
    let w = claimed(&h, "check,land,cleanup", CHECK);
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));
    commit_in_pane(&pane, &wt, "a.txt", "a\n");
    let base = move_run_branch(&h, "base.txt", "base\n");

    let report = pane.finish();

    assert_eq!(report["complete"], true, "{report:#}");
    let head = git_in(&h, &h.project, &["rev-parse", RUN_BRANCH]);
    let parent_of = git_in(&h, &h.project, &["rev-parse", &format!("{head}~1")]);
    assert_eq!(parent_of, base);
    assert!(step(&report, "land").1.contains(&head[..12]), "{report:#}");
    assert!(!wt.exists());
    let run_events = ok(&h, &["ledger", "events", "--json"]);
    assert_eq!(count(&run_events, "landed"), 1, "{run_events}");
    let task = ok(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(count(&task, "cleaned"), 1, "{task}");
}

#[test]
fn the_parent_pushes_the_land_and_a_failed_push_is_pushed_by_the_next_finish() {
    let h = world("broker-remote");
    let remote = h.root.join("remote.git");
    let url = remote.to_string_lossy().into_owned();
    git_in(&h, &h.root, &["init", "--quiet", "--bare", "remote.git"]);
    let absent = h.root.join("absent.git").to_string_lossy().into_owned();
    git_in(&h, &h.project, &["remote", "add", "origin", &absent]);
    let w = claimed(&h, "land,cleanup", "true");
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));
    commit_in_pane(&pane, &wt, "a.txt", "a\n");

    let failed = pane.finish();

    assert_eq!(failed["complete"], false, "{failed:#}");
    let (status, note) = step(&failed, "land");
    assert_eq!(status, "failed", "{failed:#}");
    let start = format!("push of {RUN_BRANCH} to origin failed: ");
    assert!(note.starts_with(&start), "{note}");
    assert!(note.contains("absent.git"), "{note}");
    let head = git_in(&h, &h.project, &["rev-parse", RUN_BRANCH]);
    assert_eq!(git_in(&h, &wt, &["rev-parse", "HEAD"]), head);

    git_in(&h, &h.project, &["remote", "set-url", "origin", &url]);
    let pushed = pane.finish();
    assert_eq!(pushed["complete"], true, "{pushed:#}");
    let (_, note) = step(&pushed, "land");
    let expected = format!("{RUN_BRANCH} pushed to origin; it holds {head}");
    assert_eq!(note, expected);
    assert_eq!(git_in(&h, &remote, &["rev-parse", RUN_BRANCH]), head);
    assert!(!wt.exists());
}

#[test]
fn a_conflict_stops_finish_and_the_worker_continues_the_rebase() {
    let h = world("broker-conflict");
    let w = claimed(&h, "check,land,cleanup", CHECK);
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));
    commit_in_pane(&pane, &wt, "a.txt", "worker\n");
    let base = move_run_branch(&h, "a.txt", "base\n");

    let report = pane.finish();

    let (status, note) = step(&report, "land");
    assert_eq!(status, "failed", "{report:#}");
    for part in [
        "a.txt",
        "horch ledger rebase-continue -- <paths>",
        "horch ledger rebase-abort",
    ] {
        assert!(note.contains(part), "{note}");
    }
    let again = pane.finish();
    assert_eq!(again["complete"], false);
    let message = again["message"].as_str().unwrap();
    assert!(message.contains("a rebase is in progress"), "{message}");

    std::fs::write(wt.join("a.txt"), "both\n").unwrap();
    let o = pane.ok(&["ledger", "rebase-continue", "--", "a.txt"]);
    assert!(o.contains("horch ledger finish"), "{o}");
    let landed = pane.finish();
    assert_eq!(landed["complete"], true, "{landed:#}");
    let parent_of = git_in(&h, &h.project, &["rev-parse", &format!("{RUN_BRANCH}~1")]);
    assert_eq!(parent_of, base);
}

#[test]
fn a_worktree_with_no_commit_is_dropped_in_the_cleanup_step() {
    let h = world("broker-no-commit");
    let w = claimed(&h, "land,cleanup", "true");
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));

    let report = pane.finish();

    assert_eq!(report["complete"], true, "{report:#}");
    assert_eq!(step(&report, "cleanup").0, "passed", "{report:#}");
    assert!(!wt.exists());
}

#[test]
fn a_red_check_after_the_rebase_leaves_a_worktree_that_takes_a_commit() {
    let h = world("broker-red");
    let w = claimed(&h, "land,cleanup", "test ! -f base.txt || test -f fix.txt");
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));
    commit_in_pane(&pane, &wt, "a.txt", "a\n");
    let base = move_run_branch(&h, "base.txt", "base\n");

    let red = pane.finish();

    let (status, note) = step(&red, "land");
    assert_eq!(status, "failed", "{red:#}");
    assert!(note.contains("after the rebase"), "{note}");
    assert_eq!(git_in(&h, &h.project, &["rev-parse", RUN_BRANCH]), base);
    commit_in_pane(&pane, &wt, "fix.txt", "fix\n");
    let green = pane.finish();
    assert_eq!(green["complete"], true, "{green:#}");
}

fn checks(h: &Harness) -> usize {
    let codex = h.calls_of("codex").into_iter();
    codex.filter(|call| call["argv"][0] == "sandbox").count()
}

#[test]
fn a_run_branch_that_moves_during_the_check_is_rebased_and_checked_again() {
    let h = world("broker-moves");
    let script = h.root.join("check.sh");
    let w = claimed(&h, "land", &format!("/bin/sh '{}'", script.display()));
    let parent = Parent::serve(&h, &w);
    let pane = Pane::new(&h, &w, &parent.socket);
    let wt = worktree_path(&pane.ok(&["ledger", "worktree", "new", "feat"]));
    commit_in_pane(&pane, &wt, "a.txt", "a\n");
    let before = git_in(&h, &h.project, &["rev-parse", RUN_BRANCH]);
    let moved = move_run_branch(&h, "base.txt", "base\n");
    let refname = format!("refs/heads/{RUN_BRANCH}");
    git_in(&h, &h.project, &["update-ref", &refname, &before]);
    let flag = h.root.join("moved");
    let wait = "do test $n -lt 600 || exit 1; n=$((n+1)); /bin/sleep 0.1; done";
    let check = format!(
        "test -f base.txt && exit 0\nn=0; until test -f '{}'; {wait}\n",
        flag.display()
    );
    std::fs::write(&script, check).unwrap();

    let report = std::thread::scope(|scope| {
        scope.spawn(|| {
            wait_for("the first check", || (checks(&h) == 1).then_some(()));
            git_in(&h, &h.project, &["update-ref", &refname, &moved]);
            std::fs::write(&flag, "").unwrap();
        });
        pane.finish()
    });

    assert_eq!(report["complete"], true, "{report:#}");
    assert_eq!(checks(&h), 2);
    let parent_of = git_in(&h, &h.project, &["rev-parse", &format!("{RUN_BRANCH}~1")]);
    assert_eq!(parent_of, moved);
    assert!(git_in(&h, &h.project, &["rev-parse", WT_BRANCH]).len() >= 40);
}
