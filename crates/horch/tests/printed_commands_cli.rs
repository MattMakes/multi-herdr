#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{model::Actor, Store};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const NAME: &str = "a $(b) `c` d'e";
const REF: &str = "a$(b)`c`d'e";
const CHECK: &str = "echo 'a' \"$(b)\" `c`\n=ls -n $HOME";
const RULE: &str = "---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths: [\"**/*.rs\"]\nkind: do\ndetects: [\"S:two-jobs\"]\n---\n# Give each function 1 job.\n";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let world = World { _tmp: tmp, root };
        for dir in ["home", "state", "data", "bin"] {
            std::fs::create_dir(world.root.join(dir)).unwrap();
        }
        std::fs::create_dir(world.proj()).unwrap();
        world.git(&["init", "-q", "-b", "main"]);
        world.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        let stand_in = world.root.join("bin/horch");
        std::fs::write(&stand_in, "#!/bin/sh\nprintf '%s\\0' \"$@\"\n").unwrap();
        std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
        world
    }

    fn proj(&self) -> PathBuf {
        self.root.join(NAME)
    }

    fn command(&self, program: &str, path: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.ledger())
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .stdin(Stdio::null());
        command
    }

    fn git(&self, args: &[&str]) -> String {
        let out = self.command("git", PATH).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn horch_as(&self, worker: Option<&str>, args: &[&str]) -> String {
        let mut command = self.command(env!("CARGO_BIN_EXE_horch"), PATH);
        if let Some(worker) = worker {
            command.env("HORCH_WORKER_ID", worker);
        }
        text(&command.args(args).output().unwrap())
    }

    fn horch(&self, args: &[&str]) -> String {
        self.horch_as(None, args)
    }

    fn ledger(&self) -> PathBuf {
        self.root.join("ledger.sqlite3")
    }

    fn with_a_claimed_task(self) -> World {
        let run = NewRun {
            slug: "alpha".into(),
            ..Default::default()
        };
        let task = NewTask::work("write", "tickets/write.md", "dev");
        Store::open(&self.ledger())
            .unwrap()
            .immediate(|tx| {
                let run = runs::create(tx, &self.proj(), &run)?;
                tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let worker = NewWorker {
                    run_id: run.run_id,
                    persona: "dev".into(),
                    role: Some(NAME.into()),
                    ..Default::default()
                };
                let worker = workers::insert(tx, &worker)?;
                tasks::claim(tx, &worker)
            })
            .unwrap();
        self
    }

    fn assert_pasted(&self, command: &str, words: &[&str]) {
        let path = format!("{}:/usr/bin:/bin", self.root.join("bin").display());
        for shell in ["sh", "zsh"] {
            if Command::new(shell).args(["-c", ":"]).output().is_err() {
                assert_eq!(shell, "zsh", "no {shell} on this machine");
                continue;
            }
            let out = self.command(shell, &path).args(["-c", command]).output();
            let out = out.unwrap();
            assert!(out.status.success(), "{shell}: {command}\n{}", text(&out));
            let printed = String::from_utf8(out.stdout).unwrap();
            let arrived: Vec<&str> = printed.split_terminator('\0').collect();
            assert_eq!(arrived, words, "{shell}: {command}");
        }
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn after<'a>(printed: &'a str, start: &str) -> &'a str {
    let rest = printed.split_once(start);
    rest.unwrap_or_else(|| panic!("no {start:?} in:\n{printed}"))
        .1
        .trim_end()
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn the_line_of_set_check_quotes_the_role_and_the_check() {
    let w = World::new().with_a_claimed_task();
    let set = ["ledger", "set-check", "T-1", CHECK, "--reason", "new"];
    let printed = w.horch(&[&set[..], &["--run", "alpha"]].concat());
    let message = format!("The check of T-1 is now `{CHECK}`. Run horch ledger finish again.");
    w.assert_pasted(after(&printed, "Run next: "), &["tell", NAME, &message]);
}

#[test]
fn the_lines_of_a_claim_with_no_task_quote_the_persona() {
    let w = World::new();
    w.horch(&["ledger", "run", "new", "alpha"]);
    let new_worker = || {
        let id = w.horch(&["ledger", "worker", "new", "--persona", NAME]);
        id.trim().to_string()
    };
    let printed = w.horch_as(Some(&new_worker()), &["ledger", "claim"]);
    let result = format!("No task for {NAME}.");
    w.assert_pasted(after(&printed, "close your pane:\n"), &["done", &result]);

    let id = new_worker();
    let printed = w.horch_as(Some(&id), &["ledger", "claim", "--json"]);
    let claim: serde_json::Value = serde_json::from_str(&printed).unwrap();
    let message = format!("[{id}] NOTE: No task for {NAME}. I exit. PID unknown.");
    w.assert_pasted(
        claim["tell"].as_str().unwrap(),
        &["tell", "orchestrator", &message],
    );
}

#[test]
fn the_warning_of_a_run_with_no_workspace_quotes_the_run() {
    let printed = World::new().horch(&["ledger", "run", "new", REF]);
    let command = "Run horch ledger run claim 'a$(b)`c`d'\\''e' in the orchestrator pane.";
    assert!(printed.contains(command), "{printed}");
}

#[test]
fn the_lines_of_a_workflow_plan_paste_with_a_path_and_a_run_that_need_quotes() {
    let w = World::new();
    let plan = ["workflow", "plan", "wf-bug-fix", "--check", "true"];
    let request = ["--request", "Fix the slow parts.", "--out", NAME];
    let printed = w.horch(&[&plan[..], &request].concat());
    let map = format!("{NAME}/MAP.md");
    let mut lines = after(&printed, "Run next: ").lines();
    w.assert_pasted(
        lines.next().unwrap(),
        &["ledger", "add-map", "--dry-run", &map],
    );
    let new_run = after(lines.next().unwrap(), "For a new run: ");
    assert!(new_run.contains("<slug>"), "{printed}");
    w.assert_pasted(
        &new_run.replace("<slug>", r"'a$(b)`c`d'\''e'"),
        &["ledger", "run", "new", REF, "--verify", "full"],
    );
}

#[test]
fn the_line_of_a_new_worktree_quotes_the_path() {
    let w = World::new();
    let printed = w.horch(&["worktree", "new", "one"]);
    let path = after(&printed, "path: ").lines().next().unwrap();
    assert!(path.contains(NAME), "{printed}");
    let command = format!("horch {}", after(&printed, "next: "));
    w.assert_pasted(&command, &["cd", path]);
}

#[test]
fn the_command_to_restore_a_moved_branch_quotes_the_value() {
    let w = World::new();
    let archive = format!("refs/horch/archive/{REF}");
    w.git(&["update-ref", &archive, "HEAD"]);
    w.git(&["commit", "-q", "--allow-empty", "-m", "next"]);
    let branch = format!("restored/{REF}");
    w.git(&["branch", &branch]);
    let printed = w.horch(&["worktree", "restore", REF]);
    let command = format!("horch {}", after(&printed, "check it out by hand: "));
    let path = shown(&w.proj().join(".worktrees").join(REF));
    w.assert_pasted(&command, &["git", "worktree", "add", &path, &branch]);
}

#[test]
fn the_line_of_a_new_teammate_quotes_the_name() {
    let w = World::new();
    let printed = w.horch(&["teammates", "--new", NAME, "--dir", "roster"]);
    w.assert_pasted(
        after(&printed, "search finds it: "),
        &["skills", "graph", "check", "--teammate", NAME],
    );
}

#[test]
fn the_command_to_evaluate_the_rules_quotes_the_run() {
    let w = World::new();
    let rule = w.root.join("rule.md");
    std::fs::write(&rule, RULE).unwrap();
    w.horch(&["rules", "add", &shown(&rule)]);
    w.horch(&["ledger", "run", "new", REF]);
    let printed = w.horch(&["rules", "evaluate", "--run", REF, "--check"]);
    w.assert_pasted(
        after(&printed, "are not evaluated; run "),
        &["rules", "evaluate", "--run", REF, "--apply"],
    );
}

#[test]
fn the_command_to_queue_a_refused_task_text_quotes_the_text_and_the_persona() {
    let w = World::new();
    let printed = w.horch(&["spawn", NAME, CHECK]);
    let command = after(&printed, "Queue the task with:\n");
    let command = command.split_once("\nIt prints").unwrap().0.trim_start();
    w.assert_pasted(command, &["ledger", "task", CHECK, "--persona", NAME]);
}

#[test]
fn the_command_to_stop_a_live_worker_quotes_the_run() {
    let w = World::new();
    w.horch(&["ledger", "run", "new", REF]);
    let new = ["ledger", "worker", "new", "--persona", "dev", "--run", REF];
    let id = w.horch(&new).trim().to_string();
    let printed = w.horch(&["spawn", "sonnet", "--replaces", &id, "--run", REF]);
    let command = after(&printed, ". Run ");
    let command = command.split_once(", then spawn again").unwrap().0;
    w.assert_pasted(command, &["ledger", "stop", &id, "<reason>", "--run", REF]);
}
