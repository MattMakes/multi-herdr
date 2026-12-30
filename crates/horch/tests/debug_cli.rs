#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use horch_core::messaging::mail::Mail;
use horch_core::taskledger::Store;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const RUN: &str = "r1";
const DEFAULT_CHECK: &str = "true";
const HERDR: &str = "#!/bin/sh\n\
    case \"$1 $2\" in\n\
    'pane get') echo '{\"result\":{\"pane\":{\"pane_id\":\"w1:p2\",\"workspace_id\":\"w1\"}}}' ;;\n\
    'workspace list') echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\"}]}}' ;;\n\
    *) exit 1 ;;\n\
    esac\n";

struct World {
    tmp: tempfile::TempDir,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl World {
    fn new() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj()).unwrap();
        std::fs::write(w.proj().join("ticket.md"), "# Add a feature\n").unwrap();
        std::fs::write(w.proj().join("error.log"), "panicked at parse.rs:7\n").unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["add", "."]);
        w.git(&["commit", "-q", "-m", "init"]);
        let herdr = w.path("herdr");
        std::fs::write(&herdr, HERDR).unwrap();
        std::fs::set_permissions(&herdr, std::fs::Permissions::from_mode(0o755)).unwrap();
        w.ok("", &["ledger", "run", "new", RUN]);
        w
    }

    fn with_check() -> World {
        let w = World::new();
        w.set_default_check();
        w
    }

    fn set_default_check(&self) {
        let store = self.store();
        let run: String = store
            .conn()
            .query_row("SELECT run_id FROM runs", [], |r| r.get(0))
            .unwrap();
        horch_core::taskledger::finish::set_default_check(store.conn(), &run, DEFAULT_CHECK)
            .unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().canonicalize().unwrap().join(name)
    }

    fn proj(&self) -> PathBuf {
        self.path("proj")
    }

    fn store(&self) -> Store {
        Store::open(&self.path("ledger.sqlite3")).unwrap()
    }

    fn command(&self, program: &str) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b");
        cmd
    }

    fn git(&self, args: &[&str]) {
        let status = self.command("git").args(args).status().unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn run(&self, worker: &str, args: &[&str]) -> Ran {
        let o = self
            .command(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .env("XDG_DATA_HOME", self.path("data"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_WORKSPACE_ID", "w1")
            .env("HORCH_HERDR_BIN", self.path("herdr"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKER_ID", worker)
            .output()
            .unwrap();
        Ran {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn ok(&self, worker: &str, args: &[&str]) -> String {
        let ran = self.run(worker, args);
        assert_eq!(ran.code, 0, "{args:?}: {}{}", ran.out, ran.err);
        ran.out
    }

    fn hire(&self, persona: &str) -> String {
        let add = [
            "ledger",
            "add",
            "--file",
            "ticket.md",
            "--primary",
            persona,
            "--run",
            RUN,
        ];
        self.ok("", &add);
        let id = self.ok("", &["ledger", "worker", "new", "--persona", persona]);
        let id = id.trim().to_string();
        self.ok(&id, &["ledger", "claim"]);
        id
    }

    fn debug(&self, worker: &str, more: &[&str]) -> Ran {
        let mut args = vec![
            "ledger",
            "debug",
            "parser panics",
            "--evidence",
            "error.log",
        ];
        args.extend(more);
        self.run(worker, &args)
    }

    fn live_in_a_pane(&self, worker: &str, role: &str) {
        let mailbox = self.path("state").join("herdr-orchestration-w1");
        std::fs::create_dir_all(&mailbox).unwrap();
        std::fs::write(mailbox.join(format!("{role}.id")), "w1:p2").unwrap();
        self.store()
            .conn()
            .execute(
                "UPDATE workers SET role = ?2 WHERE worker_id = ?1",
                [worker, role],
            )
            .unwrap();
    }

    fn mail_of(&self, role: &str) -> Vec<String> {
        let pending = Mail::to_role(&self.path("state"), "w1", role).pending();
        pending.unwrap().into_iter().map(|m| m.text).collect()
    }

    fn debug_tasks(&self) -> i64 {
        self.count("SELECT count(*) FROM tasks WHERE primary_persona = 'debugger'")
    }

    fn notes(&self) -> i64 {
        self.count("SELECT count(*) FROM outbox WHERE key LIKE '%debug:%'")
    }

    fn count(&self, sql: &str) -> i64 {
        self.store()
            .conn()
            .query_row(sql, [], |r| r.get(0))
            .unwrap()
    }

    fn refused(&self, worker: &str, why: &str) {
        let ran = self.debug(worker, &[]);
        assert_ne!(ran.code, 0, "{}", ran.out);
        assert!(ran.err.contains(why), "{why}: {}", ran.err);
        assert_eq!((self.debug_tasks(), self.notes()), (0, 0));
    }
}

#[test]
fn a_worker_queues_1_debug_task_and_the_orchestrator_gets_1_note() {
    let w = World::with_check();
    let worker = w.hire("rust-developer");
    let first = w.debug(&worker, &["--own", "src/parse.rs"]);
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(
        first.out.contains("T-2 queued for debugger"),
        "{}",
        first.out
    );
    assert!(first.out.contains("Continue T-1"), "{}", first.out);
    let again = w.debug(&worker, &[]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("T-2"), "{}", again.out);
    assert!(again.out.contains("already"), "{}", again.out);
    assert_eq!((w.debug_tasks(), w.notes()), (1, 1));
}

#[test]
fn blocks_me_says_that_the_landing_waits() {
    let w = World::with_check();
    let worker = w.hire("rust-developer");
    let ran = w.debug(&worker, &["--blocks-me"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.contains("T-1 lands after T-2 ends"), "{}", ran.out);
}

#[test]
fn a_debugger_is_refused() {
    let w = World::with_check();
    let add = w.hire("rust-developer");
    let store = w.store();
    store
        .conn()
        .execute(
            "UPDATE workers SET persona = 'debugger' WHERE worker_id = ?1",
            [&add],
        )
        .unwrap();
    w.refused(&add, "a debugger reports no error");
}

#[test]
fn a_teammate_with_spawn_only_is_refused_from_its_execution_record() {
    let w = World::with_check();
    let worker = w.hire("skill-importer");
    w.refused(&worker, "spawn_only");
}

#[test]
fn a_pane_without_a_worker_and_a_worker_without_a_task_are_refused() {
    let w = World::with_check();
    w.refused("", "HORCH_WORKER_ID is not set");
    let idle = w.ok(
        "",
        &["ledger", "worker", "new", "--persona", "rust-developer"],
    );
    w.refused(idle.trim(), "horch ledger claim");
}

#[test]
fn a_run_without_a_default_check_is_refused() {
    let w = World::new();
    let worker = w.hire("rust-developer");
    w.refused(&worker, "QUESTION");
}

#[test]
fn debug_takes_no_check() {
    let w = World::with_check();
    let worker = w.hire("rust-developer");
    let ran = w.debug(&worker, &["--check", "true"]);
    assert_ne!(ran.code, 0);
    assert!(ran.err.contains("--check"), "{}", ran.err);
    assert_eq!(w.debug_tasks(), 0);
}

#[test]
fn a_reporter_whose_landing_waits_is_told_that_its_fix_was_cancelled() {
    let w = World::with_check();
    let worker = w.hire("rust-developer");
    w.live_in_a_pane(&worker, "rust-developer-1");
    let ran = w.debug(&worker, &["--blocks-me"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let out = w.ok("", &["ledger", "cancel", "T-2", "not a fault"]);
    assert!(!out.contains("Waiting for T-2"), "{out}");
    let mail = w.mail_of("rust-developer-1");
    assert_eq!(mail.len(), 1, "{mail:?}");
    for part in ["NOTE: T-2 was cancelled", "horch ledger finish"] {
        assert!(mail[0].contains(part), "{part}: {mail:?}");
    }
    assert_eq!(
        w.count("SELECT count(*) FROM outbox WHERE key LIKE '%cancelled%'"),
        0
    );
}
