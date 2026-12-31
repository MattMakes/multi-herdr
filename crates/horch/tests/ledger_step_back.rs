#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use horch_core::procid;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{schema, step_back, Store};
use rusqlite::{params, Connection};

const TO_A_REAL_VERSION_15: &str = "DROP TABLE task_loops; DROP TABLE task_gates;
    DROP TABLE schema_moves; PRAGMA user_version = 15; PRAGMA application_id = 0;";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn with_an_old_horch_installed() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["proj", "home", "state", "bin"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        let world = World { _tmp: tmp, root };
        place_old_horch(&world.installed_horch(), "old horch");
        world.seed();
        world
    }

    fn seed(&self) {
        let new = NewRun {
            slug: "alpha".into(),
            ..Default::default()
        };
        let task = NewTask::work("write", "tickets/write.md", "dev");
        Store::open(&self.db())
            .unwrap()
            .immediate(|tx| {
                let run = runs::create(tx, &self.root.join("proj"), &new)?;
                tasks::add(tx, &run, &task, Actor::Orchestrator)
            })
            .unwrap();
    }

    fn db(&self) -> PathBuf {
        self.root.join("ledger.sqlite3")
    }

    fn installed_horch(&self) -> PathBuf {
        self.root.join("bin/horch")
    }

    fn horch_in_the_default_folder(&self) -> PathBuf {
        let folder = self.root.join("home/.local/bin");
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("horch")
    }

    fn step_back_without_horch_on_the_path(&self) -> Output {
        self.horch(&["ledger", "step-back"])
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    }

    fn assert_refused(&self, out: &Output, named: &[&Path]) {
        let said = text(out);
        assert!(!out.status.success(), "{said}");
        for path in named {
            assert!(said.contains(path.to_str().unwrap()), "{path:?}: {said}");
        }
        assert_eq!(self.version(), schema::VERSION, "{said}");
    }

    fn horch(&self, args: &[&str]) -> Command {
        self.command(env!("CARGO_BIN_EXE_horch"), args)
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(program);
        let path = format!("{}:/usr/bin:/bin", self.root.join("bin").display());
        cmd.args(args)
            .current_dir(self.root.join("proj"))
            .env_clear()
            .env("TMPDIR", std::env::temp_dir())
            .env("PATH", path)
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", self.root.join("proj"))
            .env("HORCH_LEDGER_DB", self.db())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.horch(args).output().unwrap()
    }

    fn conn(&self) -> Connection {
        Connection::open(self.db()).unwrap()
    }

    fn version(&self) -> i64 {
        self.conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn task_titles(&self) -> Vec<String> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT title FROM tasks ORDER BY seq")
            .unwrap();
        let titles = stmt.query_map([], |r| r.get(0)).unwrap();
        titles.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn record_worker(&self, pid: u32) {
        let conn = self.conn();
        let run_id: String = conn
            .query_row("SELECT run_id FROM runs", [], |r| r.get(0))
            .unwrap();
        let new = NewWorker {
            run_id,
            persona: "dev".into(),
            role: Some("dev-1".into()),
            ..Default::default()
        };
        let worker = workers::insert(&conn, &new).unwrap();
        let started = procid::start_time(pid).unwrap() as i64;
        conn.execute(
            "UPDATE workers SET supervisor_pid = ?2, supervisor_started = ?3 WHERE worker_id = ?1",
            params![worker, pid, started],
        )
        .unwrap();
    }

    fn make_it_version_15(&self) {
        self.conn().execute_batch(TO_A_REAL_VERSION_15).unwrap();
    }
}

fn place_old_horch(path: &Path, says: &str) {
    std::fs::write(path, format!("#!/bin/sh\necho {says}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn place_this_horch(path: &Path) {
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_horch"), path).unwrap();
}

struct Running(Child);

impl Running {
    fn sleep() -> Running {
        Running(Command::new("/bin/sleep").arg("300").spawn().unwrap())
    }

    fn end(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn names_in(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_ledger_goes_back_and_the_next_horch_upgrades_it_with_every_row() {
    let w = World::with_an_old_horch_installed();
    let titles = w.task_titles();
    w.conn()
        .execute(
            "INSERT INTO workers (worker_id, kind, persona, host, legacy_record_id, status)
         VALUES ('orch', 'orchestrator', 'orchestrator', 'host', 'orch-record', 'done')",
            [],
        )
        .unwrap();

    let out = w.run(&["ledger", "step-back"]);

    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("Worktree record links saved for the next upgrade (1)."));
    assert_eq!(w.version(), step_back::TO_VERSION);
    assert_eq!(w.task_titles(), titles);

    let next = w.run(&["ledger", "status", "--run", "alpha"]);
    assert!(text(&next).contains("write"), "{}", text(&next));
    assert_eq!(w.version(), schema::VERSION);
    assert_eq!(w.task_titles(), titles);
}

#[test]
fn a_step_back_waits_for_a_live_watchdog_of_this_horch() {
    let w = World::with_an_old_horch_installed();
    let watchdog = w
        .horch(&["ledger", "watch", "--run", "alpha"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut watchdog = Running(watchdog);
    let pid = watchdog.0.id();
    let deadline = Instant::now() + Duration::from_secs(60);
    let recorded = || -> Option<u32> {
        w.conn()
            .query_row("SELECT watchdog_pid FROM runs", [], |r| r.get(0))
            .unwrap()
    };
    while recorded() != Some(pid) {
        assert!(Instant::now() < deadline, "the watchdog did not check in");
        std::thread::sleep(Duration::from_millis(50));
    }

    let out = w.run(&["ledger", "step-back"]);

    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains(&format!("kill {pid}")),
        "{}",
        text(&out)
    );
    assert_eq!(w.version(), schema::VERSION);

    watchdog.end();
    let out = w.run(&["ledger", "step-back"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.version(), step_back::TO_VERSION);
}

#[test]
fn the_printed_command_stops_a_worker_of_another_project() {
    let w = World::with_an_old_horch_installed();
    let mut worker = Running::sleep();
    w.record_worker(worker.0.id());
    let refused = w.run(&["ledger", "step-back"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let printed = text(&refused);
    let stop = printed.lines().find(|line| line.contains("ledger stop"));
    let stop = stop.unwrap_or_else(|| panic!("{printed}"));

    let stopped = w
        .command("/bin/sh", &["-c", stop])
        .env("HORCH_PROJECT_DIR", w.root.join("home"))
        .output()
        .unwrap();

    assert!(stopped.status.success(), "{}", text(&stopped));
    worker.0.wait().unwrap();
    let out = w.run(&["ledger", "step-back"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_step_back_is_refused_while_this_horch_is_the_installed_one() {
    let w = World::with_an_old_horch_installed();
    std::fs::remove_file(w.installed_horch()).unwrap();
    place_this_horch(&w.installed_horch());

    let out = w.run(&["ledger", "step-back"]);

    w.assert_refused(&out, &[&w.installed_horch()]);
    assert!(
        text(&out).contains("put the old horch back"),
        "{}",
        text(&out)
    );
}

#[test]
fn a_step_back_finds_this_horch_in_the_default_folder_when_the_path_has_no_horch() {
    let w = World::with_an_old_horch_installed();
    let default = w.horch_in_the_default_folder();
    place_this_horch(&default);

    let out = w.step_back_without_horch_on_the_path();

    w.assert_refused(&out, &[&default]);
}

#[test]
fn a_step_back_goes_on_when_only_the_default_folder_has_the_old_horch() {
    let w = World::with_an_old_horch_installed();
    place_old_horch(&w.horch_in_the_default_folder(), "old horch");

    let out = w.step_back_without_horch_on_the_path();

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.version(), step_back::TO_VERSION);
}

#[test]
fn a_step_back_is_refused_when_no_horch_is_installed() {
    let w = World::with_an_old_horch_installed();
    let default = w.horch_in_the_default_folder();

    let out = w.step_back_without_horch_on_the_path();

    w.assert_refused(&out, &[&default]);
}

#[test]
fn a_step_back_is_refused_when_the_default_folder_has_this_horch_behind_an_old_one_on_the_path() {
    let w = World::with_an_old_horch_installed();
    let default = w.horch_in_the_default_folder();
    place_this_horch(&default);

    let out = w.run(&["ledger", "step-back"]);

    w.assert_refused(&out, &[&default]);
}

#[test]
fn a_step_back_is_refused_when_the_path_and_the_default_folder_have_2_old_horches() {
    let w = World::with_an_old_horch_installed();
    let default = w.horch_in_the_default_folder();
    place_old_horch(&default, "older horch");

    let out = w.run(&["ledger", "step-back"]);

    w.assert_refused(&out, &[&w.installed_horch(), &default]);
}

#[test]
fn an_install_that_changes_the_schema_waits_for_a_live_worker_and_installs_nothing() {
    let w = World::with_an_old_horch_installed();
    w.make_it_version_15();
    let worker = Running::sleep();
    w.record_worker(worker.0.id());
    let dir = w.root.join("bin");
    let before = std::fs::read(w.installed_horch()).unwrap();

    let out = w.run(&["install", "--dir", dir.to_str().unwrap()]);

    assert!(!out.status.success(), "{}", text(&out));
    for part in [
        "the update waits",
        "worker dev-1 of run alpha",
        "Nothing was installed",
    ] {
        assert!(text(&out).contains(part), "{part}: {}", text(&out));
    }
    assert_eq!(names_in(&dir), ["horch"]);
    assert_eq!(std::fs::read(w.installed_horch()).unwrap(), before);
    assert_eq!(w.version(), 15);
}
