#![cfg(unix)]

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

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
