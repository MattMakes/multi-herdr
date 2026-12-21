#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use horch_core::runtime::machine::{self, Known};
use horch_core::taskledger::Store;
use serde_json::{json, Value};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const GATED_MAP: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n\
    | 01 | [A](a.md) | | operator: Ship it? |\n";

const TICKET: &str = "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
    **Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** feature\n\
    **Check:** `true`\n**Own:** `src/a.rs`\n\n## Goal\n\nDo A.\n";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let w = World { _tmp: tmp, root };
        std::fs::create_dir_all(w.project()).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w.set_load(0.0);
        w.ok("10:00", &["ledger", "run", "new", "r1"]);
        w
    }

    fn with_task() -> World {
        let w = World::new();
        w.add("10:01", "a");
        w
    }

    fn project(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn set_load(&self, load: f64) {
        let mut machine = machine::probe(&self.root, &Default::default(), None);
        machine.os = "linux".into();
        machine.cpus = Known::Known(4);
        machine.load_average_1m = Some(load);
        let text = serde_json::to_string(&machine).unwrap();
        std::fs::write(self.root.join("machine.json"), text).unwrap();
    }

    fn command(&self, time: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_horch"));
        command
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_MACHINE_FILE", self.root.join("machine.json"))
            .env("HORCH_NOW", format!("2026-12-20T{time}:00Z"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .stdin(Stdio::null());
        command
    }

    fn ok(&self, time: &str, args: &[&str]) -> String {
        let out = self.command(time, args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", err_of(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn ok_as(&self, worker: &str, time: &str, args: &[&str]) {
        let out = self
            .command(time, args)
            .env("HORCH_WORKER_ID", worker)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {}", err_of(&out));
    }

    fn add(&self, time: &str, name: &str) {
        let file = self.project().join(format!("{name}.md"));
        std::fs::write(&file, format!("# {name}\n")).unwrap();
        let file = file.to_str().unwrap();
        self.ok(
            time,
            &["ledger", "add", "--file", file, "--primary", "opus"],
        );
    }

    fn watch(&self, time: &str) {
        self.ok(time, &["ledger", "watch", "--once"]);
    }

    fn status(&self) -> Value {
        let out = self.ok("12:00", &["ledger", "auto-spawn", "status", "--json"]);
        serde_json::from_str(&out).unwrap()
    }

    fn texts(&self, sql: &str) -> Vec<String> {
        let store = Store::open(&self.root.join("ledger.sqlite3")).unwrap();
        let mut stmt = store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn waits(&self) -> Vec<String> {
        self.texts(
            "SELECT 'T-' || t.seq || ' ' || w.reason || COALESCE('/' || w.sub_reason, '')
                || ' ' || substr(w.started_at, 12, 5)
                || '-' || COALESCE(substr(w.ended_at, 12, 5), '')
             FROM task_waits w JOIN tasks t ON t.task_id = w.task_id ORDER BY w.wait_id",
        )
    }

    fn states(&self) -> Vec<String> {
        self.texts(
            "SELECT state || ' ' || substr(started_at, 12, 5)
                || '-' || COALESCE(substr(ended_at, 12, 5), '')
             FROM run_states ORDER BY state_id",
        )
    }

    fn wakes(&self, event: &str) -> Vec<String> {
        self.texts(&format!(
            "SELECT text FROM outbox WHERE event = '{event}' ORDER BY rowid"
        ))
    }
}

fn err_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn pause_and_resume_change_what_status_prints() {
    let w = World::with_task();
    assert_eq!(
        w.ok("10:02", &["ledger", "auto-spawn", "status"]),
        "Automatic worker spawning of run r1 is on.\n"
    );
    let pause = [
        "ledger",
        "auto-spawn",
        "pause",
        "--run",
        "r1",
        "--reason",
        "re-plan",
    ];
    assert_eq!(
        w.ok("10:03", &pause),
        "Automatic worker spawning of run r1 is paused.\n"
    );
    assert_eq!(
        w.ok("10:04", &["ledger", "auto-spawn", "status"]),
        "Automatic worker spawning of run r1 is paused: re-plan.\n\
         T-1 gets no worker: auto_spawn_paused re-plan\n"
    );
    let paused = w.status();
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["reason"], "re-plan");
    assert_eq!(paused["active_refusals"][0]["reason"], "auto_spawn_paused");
    w.ok("10:05", &["ledger", "auto-spawn", "resume"]);
    assert_eq!(
        w.status(),
        json!({"paused": false, "reason": null, "active_refusals": [], "recent_events": []})
    );
    assert_eq!(
        w.texts("SELECT actor || ': ' || text FROM events WHERE kind = 'note'"),
        [
            "operator: Automatic worker spawning is paused: re-plan",
            "operator: Automatic worker spawning is resumed."
        ]
    );
}

#[test]
fn a_worker_may_not_pause_the_run() {
    let w = World::with_task();
    let worker = w.ok("10:02", &["ledger", "worker", "new", "--persona", "opus"]);
    let out = w
        .command("10:03", &["ledger", "auto-spawn", "pause"])
        .env("HORCH_WORKER_ID", worker.trim())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = err_of(&out);
    assert!(err.contains("is for the orchestrator"), "{err}");
    assert_eq!(w.status()["paused"], false);
}

#[test]
fn pause_and_resume_move_the_wait_span_at_once() {
    let w = World::with_task();
    w.ok("10:02", &["ledger", "auto-spawn", "pause"]);
    w.ok("10:03", &["ledger", "auto-spawn", "resume"]);
    assert_eq!(
        w.waits(),
        [
            "T-1 no_worker_spawned 10:01-10:02",
            "T-1 spawn_refused/auto_spawn_paused 10:02-10:03",
            "T-1 no_worker_spawned 10:03-",
        ]
    );
}

#[test]
fn a_task_command_moves_the_wait_and_run_state_spans_at_once() {
    let w = World::with_task();
    w.ok("10:02", &["ledger", "hold", "T-1", "wait for the design"]);
    w.ok("10:03", &["ledger", "requeue", "T-1", "designed"]);
    let worker = w.ok("10:04", &["ledger", "worker", "new", "--persona", "opus"]);
    w.ok_as(worker.trim(), "10:05", &["ledger", "claim"]);
    assert_eq!(
        w.waits(),
        [
            "T-1 no_worker_spawned 10:01-10:02",
            "T-1 held/operator_hold 10:02-10:03",
            "T-1 no_worker_spawned 10:03-10:05",
        ]
    );
    assert_eq!(
        w.states(),
        [
            "finished_but_not_closed 10:00-10:01",
            "waiting_on_orchestrator 10:01-10:02",
            "waiting_on_operator 10:02-10:03",
            "waiting_on_orchestrator 10:03-10:05",
            "working 10:05-",
        ]
    );
}

#[test]
fn a_closed_run_has_no_open_span() {
    let w = World::with_task();
    let close = ["ledger", "run", "close", "--abandon", "not needed"];
    w.ok("10:02", &close);
    let open = "SELECT 'open' FROM task_waits WHERE ended_at IS NULL
        UNION ALL SELECT 'open' FROM run_states WHERE ended_at IS NULL";
    assert_eq!(w.texts(open), [""; 0]);
    assert!(w.states().last().unwrap().ends_with("-10:02"));
}

#[test]
fn a_load_hold_stays_1_span_across_passes_and_commands_until_the_load_falls() {
    let w = World::with_task();
    w.set_load(9.0);
    w.watch("10:02");
    w.set_load(11.0);
    w.watch("10:03");
    w.add("10:04", "b");
    assert_eq!(
        w.waits(),
        [
            "T-1 no_worker_spawned 10:01-10:02",
            "T-1 spawn_refused/load_limit 10:02-",
            "T-2 no_worker_spawned 10:04-",
        ]
    );
    let refusal = &w.status()["active_refusals"][0];
    assert_eq!(refusal["cause_ref"], "4 CPUs at limit 4.00: load 9.00");
    assert_eq!(w.states().last().unwrap(), "waiting_on_orchestrator 10:04-");
    assert!(w
        .states()
        .contains(&"waiting_on_capacity 10:02-10:04".to_string()));
    assert_eq!(w.status()["recent_events"].as_array().unwrap().len(), 1);
}

#[test]
fn passes_send_1_wake_for_repeated_launch_failures_and_no_startable_wake() {
    let w = World::with_task();
    for time in ["10:02", "10:05", "10:08", "10:11"] {
        w.watch(time);
    }
    assert_eq!(w.wakes("startable"), [""; 0]);
    let decisions: Vec<String> = w
        .wakes("held")
        .into_iter()
        .filter(|text| text.contains("gets no worker"))
        .collect();
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert!(decisions[0].contains("T-1"), "{decisions:?}");
    assert!(decisions[0].contains("HORCH_WORKSPACE_ID"), "{decisions:?}");
    assert_eq!(
        w.status()["active_refusals"][0]["reason"],
        "harness_unavailable"
    );
}

#[test]
fn a_gate_question_is_asked_and_the_opened_gate_wakes_nobody() {
    let w = World::new();
    let tickets = w.project().join("tickets");
    std::fs::create_dir_all(&tickets).unwrap();
    std::fs::write(tickets.join("MAP.md"), GATED_MAP).unwrap();
    std::fs::write(tickets.join("a.md"), TICKET).unwrap();
    w.ok("10:01", &["ledger", "add-map", "tickets/MAP.md"]);
    w.watch("10:02");
    let asked = w.wakes("held");
    assert!(
        asked.iter().any(|text| text.contains("Ship it?")),
        "{asked:?}"
    );
    assert_eq!(w.waits(), ["T-1 held/workflow_gate 10:01-"]);
    w.ok("10:03", &["ledger", "requeue", "T-1", "yes"]);
    assert_eq!(w.wakes("startable"), [""; 0]);
}

#[test]
fn a_paused_run_wakes_the_orchestrator_for_a_startable_task() {
    let w = World::with_task();
    w.ok("10:02", &["ledger", "auto-spawn", "pause"]);
    w.ok("10:03", &["ledger", "hold", "T-1", "wait"]);
    w.ok("10:04", &["ledger", "requeue", "T-1", "go"]);
    assert_eq!(
        w.wakes("startable"),
        ["[horch] NOTE: Tasks can start: T-1. Spawn: opus x1."]
    );
}

struct LiveRun {
    world: World,
    run_id: String,
    workspace: String,
}

impl LiveRun {
    fn new() -> LiveRun {
        let world = World::with_task();
        let run_id = world.texts("SELECT run_id FROM runs").remove(0);
        let workspace = format!("w{}", run_id.replace('-', ""));
        let store = Store::open(&world.root.join("ledger.sqlite3")).unwrap();
        store
            .conn()
            .execute("UPDATE runs SET workspace_id = ?1", [&workspace])
            .unwrap();
        let registry = world
            .root
            .join(format!("state/herdr-orchestration-{workspace}"));
        std::fs::create_dir_all(&registry).unwrap();
        std::fs::write(registry.join("orchestrator.id"), "p1").unwrap();
        LiveRun {
            world,
            run_id,
            workspace,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.world.command("10:02", args);
        command
            .env_remove("HORCH_NO_WATCHDOG")
            .env_remove("HORCH_NO_WAKE")
            .env("HORCH_HERDR_BIN", "/usr/bin/false")
            .env("HORCH_HC_BIN", "/usr/bin/false")
            .env("HORCH_FAULT", "watchdog-start-ms:60000");
        command
    }

    fn command_on_a_ledger_copy(&self, args: &[&str]) -> Command {
        let mut command = self.command(args);
        command.env_remove("HORCH_STATE_DIR");
        command
    }

    fn command_with_all_paths_moved(&self, args: &[&str]) -> Command {
        let mut command = self.command(args);
        command.env("HORCH_STATE_DIR", self.world.root.join("scratch-state"));
        command
    }

    fn assert_a_telemetry_server_starts_no_daemon(&self, mut command: Command, state: &Path) {
        let child = command
            .env("PATH", "/usr/bin:/bin")
            .env("HORCH_TELEMETRY_PORT", "0")
            .env("HORCH_WORKSPACE_ID", &self.workspace)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let server = TelemetryServer(Some(child));
        let board = server.get(state, "/api/runs");
        assert!(board.contains("\"r1\""), "{board}");
        self.assert_no_watchdog("while the server runs");
        let out = server.stop();
        assert!(out.status.success(), "{}", err_of(&out));
        self.assert_no_daemon_after(&["telemetry"], &out);
        assert_eq!(self.world.status()["active_refusals"], json!([]));
    }

    fn assert_no_watchdog(&self, when: &str) {
        assert_eq!(self.watchdog(), None, "{when}");
        assert_eq!(self.daemons(), [""; 0], "{when}");
    }

    fn watchdog(&self) -> Option<(u32, u64)> {
        let store = Store::open(&self.world.root.join("ledger.sqlite3")).unwrap();
        let recorded: (Option<u32>, Option<i64>) = store
            .conn()
            .query_row("SELECT watchdog_pid, watchdog_started FROM runs", [], |r| {
                r.try_into()
            })
            .unwrap();
        recorded.0.zip(recorded.1.map(|started| started as u64))
    }

    fn daemons(&self) -> Vec<String> {
        let listed = Command::new("ps")
            .args(["-axww", "-o", "command="])
            .output()
            .unwrap();
        assert!(listed.status.success());
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.contains(&self.run_id) || line.contains(&self.workspace))
            .map(String::from)
            .collect()
    }

    fn assert_no_daemon_after(&self, args: &[&str], out: &Output) {
        assert_eq!(self.daemons(), [""; 0], "{args:?}: {}", err_of(out));
        assert_eq!(self.watchdog(), None, "{args:?}: {}", err_of(out));
    }
}

impl Drop for LiveRun {
    fn drop(&mut self) {
        if let Some((pid, started)) = self.watchdog() {
            horch_core::procid::signal_same(pid, started, 9);
        }
    }
}

struct TelemetryServer(Option<Child>);

impl TelemetryServer {
    fn get(&self, state: &Path, route: &str) -> String {
        let file = state.join("telemetry/server.json");
        let until = Instant::now() + Duration::from_secs(60);
        let info: Value = loop {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            if let Ok(info) = serde_json::from_str(&text) {
                break info;
            }
            assert!(Instant::now() < until, "no telemetry server started");
            std::thread::sleep(Duration::from_millis(20));
        };
        let port = info["port"].as_u64().unwrap() as u16;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "GET {route} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    fn stop(mut self) -> Output {
        let child = self.0.take().unwrap();
        let started = horch_core::procid::start_time(child.id()).unwrap();
        assert!(horch_core::procid::signal_same(child.id(), started, 15));
        child.wait_with_output().unwrap()
    }
}

impl Drop for TelemetryServer {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[test]
fn a_telemetry_server_on_a_ledger_copy_starts_no_watchdog_and_no_courier() {
    let live = LiveRun::new();
    let state = live.world.root.join("home/.local/state/horch");
    live.assert_a_telemetry_server_starts_no_daemon(
        live.command_on_a_ledger_copy(&["telemetry"]),
        &state,
    );
}

#[test]
fn a_telemetry_server_with_all_paths_moved_starts_no_watchdog_and_no_courier() {
    let live = LiveRun::new();
    let state = live.world.root.join("scratch-state");
    live.assert_a_telemetry_server_starts_no_daemon(
        live.command_with_all_paths_moved(&["telemetry"]),
        &state,
    );
}

#[test]
fn a_telemetry_server_of_the_real_ledger_starts_no_watchdog() {
    let live = LiveRun::new();
    let state = live.world.root.join("state");
    live.assert_a_telemetry_server_starts_no_daemon(live.command(&["telemetry"]), &state);
}

#[test]
fn a_write_to_a_ledger_copy_with_a_scratch_state_folder_starts_no_watchdog() {
    let live = LiveRun::new();
    let args = ["ledger", "auto-spawn", "resume"];
    let out = live
        .command_with_all_paths_moved(&args)
        .env("HORCH_WORKSPACE_ID", &live.workspace)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", err_of(&out));
    live.assert_no_daemon_after(&args, &out);
    let why = format!("has no pane of workspace {}", live.workspace);
    assert!(err_of(&out).contains(&why), "{}", err_of(&out));
}

#[test]
fn a_watchdog_of_a_ledger_copy_with_a_scratch_state_folder_spawns_no_worker() {
    let live = LiveRun::new();
    let herdr = live.world.root.join("herdr");
    let calls = live.world.root.join("herdr-calls");
    let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 1\n", calls.display());
    std::fs::write(&herdr, script).unwrap();
    std::fs::set_permissions(&herdr, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = live
        .command_with_all_paths_moved(&["ledger", "watch", "--once"])
        .env_remove("HORCH_FAULT")
        .env("HORCH_NO_WAKE", "1")
        .env("HORCH_HERDR_BIN", &herdr)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", err_of(&out));
    let refusal = &live.world.status()["active_refusals"][0];
    assert_eq!(refusal["reason"], "foreign_ledger", "{refusal}");
    let calls = std::fs::read_to_string(&calls).unwrap_or_default();
    assert!(!calls.contains("split"), "{calls}");
}

#[test]
fn a_ledger_read_starts_no_watchdog_and_no_courier() {
    let live = LiveRun::new();
    let reads: [&[&str]; 11] = [
        &["ledger", "facts"],
        &["ledger", "status"],
        &["ledger", "show", "T-1"],
        &["ledger", "steps", "T-1"],
        &["ledger", "path"],
        &["ledger", "plan-workers"],
        &["ledger", "unfinished"],
        &["ledger", "events"],
        &["ledger", "auto-spawn", "status"],
        &["ledger", "run", "list"],
        &["ledger", "run", "notices"],
    ];
    for args in reads {
        let out = live.command(args).output().unwrap();
        assert!(!err_of(&out).contains("error:"), "{}", err_of(&out));
        live.assert_no_daemon_after(args, &out);
    }
}

#[test]
fn a_ledger_write_starts_the_quiet_watchdog() {
    let live = LiveRun::new();
    let out = live
        .command(&["ledger", "auto-spawn", "resume"])
        .output()
        .unwrap();
    assert!(err_of(&out).contains("started it (PID"), "{}", err_of(&out));
    assert!(live.watchdog().is_some());
}

#[test]
fn a_write_to_a_ledger_copy_starts_no_watchdog_and_says_why() {
    let live = LiveRun::new();
    let args = ["ledger", "auto-spawn", "resume"];
    let out = live.command_on_a_ledger_copy(&args).output().unwrap();
    assert!(out.status.success(), "{}", err_of(&out));
    live.assert_no_daemon_after(&args, &out);
    assert!(
        err_of(&out).contains("the watchdog of run r1 is not started: HORCH_LEDGER_DB names"),
        "{}",
        err_of(&out)
    );
}

#[test]
fn a_courier_that_ends_on_a_ledger_copy_starts_no_watchdog() {
    let live = LiveRun::new();
    let args = ["mail", "courier", "--workspace", &live.workspace];
    let out = live.command_on_a_ledger_copy(&args).output().unwrap();
    assert!(out.status.success(), "{}", err_of(&out));
    live.assert_no_daemon_after(&args, &out);
}

#[test]
fn a_watchdog_of_a_ledger_copy_spawns_no_worker_and_records_why() {
    let w = World::with_task();
    let out = w
        .command("10:02", &["ledger", "watch", "--once"])
        .env_remove("HORCH_STATE_DIR")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", err_of(&out));
    let refusal = &w.status()["active_refusals"][0];
    assert_eq!(refusal["reason"], "foreign_ledger");
    let cause = refusal["cause_ref"].as_str().unwrap();
    assert!(cause.contains("HORCH_STATE_DIR"), "{cause}");
    assert_eq!(w.states().last().unwrap(), "waiting_on_orchestrator 10:01-");
}
