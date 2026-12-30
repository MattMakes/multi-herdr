#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use horch_core::messaging::mail::Mail;

const PANE: &str = "w1:p2";
const HC_PANE: &str = "t1";
const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const KILL_THE_PANE: &str =
    "kill -9 \"$(cat done.pid)\" 2>/dev/null && echo killed > closed || echo \"$3\" > closed";
const CLOSING_LINE: &str = "The summary is recorded. This pane closes in 2 s. End your turn now.\n";
const BOUND: Duration = Duration::from_secs(120);

struct World {
    _no_courier: std::fs::File,
    tmp: tempfile::TempDir,
}

impl World {
    fn new(close_body: &str) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let mail = Mail::under(&tmp.path().join("state"), "w1");
        mail.ensure_dir().unwrap();
        let _no_courier = mail.lock_courier().unwrap().unwrap();
        let w = World { _no_courier, tmp };
        std::fs::create_dir_all(w.path("proj")).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w.write_herdr(close_body);
        w.ok(&[
            "ledger",
            "legacy",
            "add",
            "--record-id",
            "r1",
            "--agent",
            "claude",
            "--tier",
            "t",
            "--model",
            "m",
            "--role",
            "dev1",
            "--task",
            "do it",
        ]);
        w
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(self.path("proj"))
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn write_herdr(&self, close_body: &str) {
        let herdr = self.path("herdr");
        let root = self.tmp.path().display();
        let script = format!(
            "#!/bin/sh\n\
             cd '{root}'\n\
             case \"$1 $2\" in\n\
             'warm ') ;;\n\
             'pane get') echo '{{\"result\":{{\"pane\":{{\"pane_id\":\"{PANE}\",\"workspace_id\":\"w1\"}}}}}}' ;;\n\
             'pane close') {close_body} ;;\n\
             *) exit 1 ;;\n\
             esac\n"
        );
        write_executable(&herdr, &script);
    }

    fn horch(&self, args: &[&str]) -> Command {
        self.horch_at(Path::new(env!("CARGO_BIN_EXE_horch")), args)
    }

    fn horch_at(&self, exe: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .current_dir(self.path("proj"))
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_PROJECT_DIR", self.path("proj"))
            .env("HORCH_HERDR_BIN", self.path("herdr"))
            .env("HORCH_FAULT", "done-push-budget-ms:1")
            .env("HORCH_NO_WATCHDOG", "1")
            .stdin(Stdio::null());
        cmd
    }

    fn ok(&self, args: &[&str]) -> String {
        self.ok_as("", args)
    }

    fn ok_as(&self, worker: &str, args: &[&str]) -> String {
        let o = self
            .horch(args)
            .env("HORCH_WORKER_ID", worker)
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        String::from_utf8(o.stdout).unwrap()
    }

    fn finished_task(&self) -> String {
        std::fs::write(self.path("proj/t1.md"), "# Ticket One\n\n**Check:** none\n").unwrap();
        self.ok(&["ledger", "run", "new", "r1", "--steps", "check,cleanup"]);
        self.ok(&["ledger", "add", "--file", "t1.md", "--primary", "dev"]);
        let id = self.ok(&["ledger", "worker", "new", "--persona", "dev"]);
        let id = id.trim().to_string();
        self.ok_as(&id, &["ledger", "claim"]);
        self.ok_as(&id, &["ledger", "worktree", "new", "feat"]);
        self.ok_as(&id, &["ledger", "finish"]);
        id
    }

    fn in_pane(&self, worker: &str, args: &[&str]) -> Output {
        let cmd = self.pane_command(self.horch(args), worker);
        self.output_of(cmd)
    }

    fn pane_command(&self, mut cmd: Command, worker: &str) -> Command {
        cmd.env("HERDR_PANE_ID", PANE)
            .env("HORCH_WORKSPACE_ID", "w1")
            .env("HORCH_ROLE", "dev1")
            .env("HORCH_RECORD_ID", "r1")
            .env("HORCH_WORKER_ID", worker)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    fn output_of(&self, mut cmd: Command) -> Output {
        let child = cmd.spawn().unwrap();
        std::fs::write(self.path("done.pid"), child.id().to_string()).unwrap();
        child.wait_with_output().unwrap()
    }
}

fn hc_world() -> (World, PathBuf) {
    let w = World::new("exit 1");
    let hc = w.path("hc");
    let root = w.tmp.path().display();
    let script = format!(
        "#!/bin/sh\n\
         cd '{root}'\n\
         case \"$1\" in\n\
         warm) ;;\n\
         get) echo '{{\"address\":\"{HC_PANE}\",\"state\":\"running\",\"labels\":{{\"herdr.space\":\"w1\"}}}}' ;;\n\
         kill) kill -9 \"$(cat done.pid)\" 2>/dev/null && echo killed > closed; echo '{{}}' ;;\n\
         rm) test -f closed || echo \"$2\" > closed ;;\n\
         *) exit 1 ;;\n\
         esac\n"
    );
    write_executable(&hc, &script);
    (w, hc)
}

fn write_executable(path: &Path, script: &str) {
    std::fs::write(path, script).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(path, mode).unwrap();
    warm(path);
}

fn removable_horch(w: &World) -> PathBuf {
    let copy = w.path("horch");
    std::fs::copy(env!("CARGO_BIN_EXE_horch"), &copy).unwrap();
    let until = Instant::now() + BOUND;
    while Command::new(&copy)
        .arg("--version")
        .env_clear()
        .output()
        .is_err()
    {
        assert!(Instant::now() < until, "warming {}", copy.display());
        std::thread::sleep(Duration::from_millis(10));
    }
    copy
}

fn warm(path: &Path) {
    let until = Instant::now() + BOUND;
    while Command::new(path).arg("warm").status().is_err() {
        assert!(Instant::now() < until, "warming {}", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn wait_for(path: &Path) -> String {
    let until = Instant::now() + BOUND;
    loop {
        match std::fs::read_to_string(path) {
            Ok(text) if !text.is_empty() => return text,
            _ => assert!(Instant::now() < until, "{} was not written", path.display()),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_done_then_closed(w: &World, done: &Output, stdout: &str) {
    assert_eq!(done.status.code(), Some(0), "{}", text(done));
    assert_eq!(String::from_utf8_lossy(&done.stdout), stdout);
    assert_eq!(wait_for(&w.path("closed")).trim(), PANE);
}

#[test]
fn done_exits_0_with_its_whole_output_before_the_pane_closes() {
    let w = World::new(KILL_THE_PANE);
    let done = w.in_pane("", &["done", "finished"]);
    assert_done_then_closed(&w, &done, CLOSING_LINE);
}

#[test]
fn ledger_done_exits_0_with_its_whole_output_before_the_pane_closes() {
    let w = World::new(KILL_THE_PANE);
    let worker = w.finished_task();
    let done = w.in_pane(&worker, &["ledger", "done", "finished"]);
    assert_done_then_closed(&w, &done, &format!("T-1 done.\n{CLOSING_LINE}"));
}

#[test]
fn a_pane_that_cannot_be_closed_is_recorded_for_the_supervisor() {
    let w = World::new("echo refused > closed; echo refused >&2; exit 1");
    let worker = w.finished_task();
    let done = w.in_pane(&worker, &["ledger", "done", "finished"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done));
    wait_for(&w.path("closed"));
    let until = Instant::now() + BOUND;
    let failed = loop {
        let shown = w.ok(&["ledger", "show", &worker, "--json"]);
        let shown: serde_json::Value = serde_json::from_str(&shown).unwrap();
        if let Some(stop) = shown["stops"].as_array().unwrap().first() {
            break stop.clone();
        }
        assert!(Instant::now() < until, "no stops row: {shown}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(failed["requested_by"], "self", "{failed}");
    assert_eq!(failed["target"], "pane", "{failed}");
    assert_eq!(failed["result"], "error", "{failed}");
}

#[test]
fn done_on_the_hc_backend_closes_the_terminal_after_it_returns() {
    let (w, hc) = hc_world();
    let mut cmd = w.pane_command(w.horch(&["done", "finished"]), "");
    cmd.env_remove("HERDR_PANE_ID")
        .env("HORCH_BACKEND", "hc")
        .env("HC_TERMINAL_ID", HC_PANE)
        .env("HORCH_HC_BIN", hc);
    let done = w.output_of(cmd);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done));
    assert_eq!(String::from_utf8_lossy(&done.stdout), CLOSING_LINE);
    assert_eq!(wait_for(&w.path("closed")).trim(), HC_PANE);
}

#[test]
fn done_closes_the_pane_at_once_when_the_close_helper_cannot_start() {
    let w = World::new("echo \"$3\" > closed");
    let exe = removable_horch(&w);
    let herdr = std::fs::read_to_string(w.path("herdr")).unwrap();
    let removes = herdr.replace("'pane get') ", "'pane get') rm -f horch; ");
    write_executable(&w.path("herdr"), &removes);
    let cmd = w.pane_command(w.horch_at(&exe, &["done", "finished"]), "");
    let done = w.output_of(cmd);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done));
    assert!(
        String::from_utf8_lossy(&done.stderr).contains("horch done: closing the pane now ("),
        "{}",
        text(&done)
    );
    assert!(
        !String::from_utf8_lossy(&done.stdout).contains("closes in"),
        "{}",
        text(&done)
    );
    let closed = std::fs::read_to_string(w.path("closed")).unwrap();
    assert_eq!(closed.trim(), PANE, "{}", text(&done));
}
