use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use horch_e2e::harness::{fixtures, wait_for, Harness};
use serde_json::Value;

use super::support::*;

#[test]
fn a_spawned_worker_records_its_pids_session_and_checkins() {
    let mut h = fleet("tl-spawn", "exec,stay");
    h.set("HORCH_HOSTNAME", "test-host");
    ok(
        &h,
        &["ledger", "run", "new", "gamma", "--heartbeat-every", "1"],
    );
    let p = ticket(&h, "01-a", "# 01: A\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "codex-terra",
        ],
    );

    let o = h.run(&[
        "spawn",
        "codex-terra",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let pane = out(&o).lines().last().unwrap().trim().to_string();
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let w = st["workers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["worker"]["kind"] == "worker")
        .expect("spawn wrote a worker row")["worker"]
        .clone();
    let id = w["worker_id"].as_str().unwrap().to_string();
    assert_eq!(w["persona"], "codex-terra");
    assert_eq!(w["pane_id"], pane.as_str());
    assert_eq!(w["host"], "test-host");

    let w = wait_for("both PIDs", || {
        let w = worker_json(&h, &id);
        (w["agent_pid"].is_i64() && w["supervisor_pid"].is_i64()).then_some(w)
    });
    for (pid, started) in [
        ("supervisor_pid", "supervisor_started"),
        ("agent_pid", "agent_started"),
    ] {
        let pid = w[pid].as_i64().unwrap() as u32;
        let want = horch_core::procid::start_time(pid).expect("the process runs");
        assert_eq!(w[started].as_i64().unwrap() as u64, want, "{pid}");
    }
    wait_for("the agent's task names horch ledger claim", || {
        h.calls_of("codex")
            .into_iter()
            .rev()
            .find(|c| c["argv"].to_string().contains("horch ledger claim"))
    });

    let first = w["last_checkin_at"].as_str().unwrap().to_string();
    wait_for("2 more checkins", || {
        let a = worker_json(&h, &id)["last_checkin_at"]
            .as_str()?
            .to_string();
        (a > first).then_some(())?;
        std::thread::sleep(Duration::from_millis(1100));
        let b = worker_json(&h, &id)["last_checkin_at"]
            .as_str()?
            .to_string();
        (b > a).then_some(())
    });
    let w = wait_for("the session", || {
        let w = worker_json(&h, &id);
        w["session_id"].is_string().then_some(w)
    });
    let w = if w["transcript_path"].is_string() {
        w
    } else {
        wait_for("the transcript", || {
            let w = worker_json(&h, &id);
            w["transcript_path"].is_string().then_some(w)
        })
    };
    assert!(
        Path::new(w["transcript_path"].as_str().unwrap()).is_file(),
        "{w}"
    );
    assert_the_end_of_the_agent_is_recorded(&h, &id, &w);
}

fn assert_the_end_of_the_agent_is_recorded(h: &Harness, id: &str, w: &Value) {
    ok_as(h, id, &["ledger", "claim"]);
    let agent = w["agent_pid"].as_i64().unwrap() as u32;
    let started = w["agent_started"].as_i64().unwrap() as u64;
    assert!(horch_core::procid::signal_same(
        agent,
        started,
        libc_sigterm()
    ));
    let w = wait_for("the exit", || {
        let w = worker_json(h, id);
        (w["status"] == "incomplete").then_some(w)
    });
    assert!(
        w["end_reason"]
            .as_str()
            .unwrap()
            .contains("before horch ledger done"),
        "{w}"
    );
    let checkin = w["last_checkin_at"].as_str().unwrap().to_string();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(
        worker_json(h, id)["last_checkin_at"].as_str().unwrap(),
        checkin,
        "checkins stop with the agent"
    );
    let t = json_of(h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "queued");
    assert!(
        t["task"]["priority"].as_i64().unwrap() < 0,
        "first in line: {t}"
    );
}

fn libc_sigterm() -> i32 {
    15
}

#[test]
fn stopping_one_of_three_workers_leaves_the_others_running() {
    let mut h = fleet("tl-stop", "exec,stay");
    h.set("HORCH_STOP_GRACE_MS", "2000");
    ok(
        &h,
        &["ledger", "run", "new", "delta", "--heartbeat-every", "1"],
    );
    for n in 0..3 {
        let p = ticket(&h, &format!("t{n}"), &format!("# T{n}\n"));
        ok(
            &h,
            &[
                "ledger",
                "add",
                "--file",
                &p.to_string_lossy(),
                "--primary",
                "codex-terra",
            ],
        );
    }
    let mut ids = Vec::new();
    for _ in 0..3 {
        let o = h.run(&[
            "spawn",
            "codex-terra",
            "--from-pane",
            "w1:p1",
            "--no-tile",
            "--force",
        ]);
        assert!(o.status.success(), "{}", text(&o));
    }
    let st = json_of(&h, &["ledger", "status", "--json"]);
    for w in st["workers"].as_array().unwrap() {
        if w["worker"]["kind"] == "worker" {
            ids.push(w["worker"]["worker_id"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(ids.len(), 3);
    let pids: Vec<(u32, u64)> = ids
        .iter()
        .map(|id| {
            let w = wait_for("the agent PID", || {
                let w = worker_json(&h, id);
                w["agent_started"].is_i64().then_some(w)
            });
            (
                w["agent_pid"].as_i64().unwrap() as u32,
                w["agent_started"].as_i64().unwrap() as u64,
            )
        })
        .collect();
    for id in &ids {
        ok_as(&h, id, &["ledger", "claim"]);
    }
    let o = ok(&h, &["ledger", "stop", &ids[0], "the operator dropped it"]);
    assert!(o.contains("Stopped"), "{o}");
    assert!(
        !horch_core::procid::alive(pids[0].0, Some(pids[0].1)),
        "the stopped agent is gone"
    );
    assert!(horch_core::procid::alive(pids[1].0, Some(pids[1].1)));
    assert!(horch_core::procid::alive(pids[2].0, Some(pids[2].1)));
    let shown = json_of(&h, &["ledger", "show", &ids[0], "--json"]);
    assert_eq!(shown["worker"]["status"], "stopped");
    let stops = shown["stops"].as_array().unwrap();
    let agent = stops.iter().find(|s| s["target"] == "agent").unwrap();
    assert_eq!(agent["pid"].as_i64().unwrap() as u32, pids[0].0);
    assert_eq!(agent["pid_started"].as_i64().unwrap() as u64, pids[0].1);
    assert_eq!(agent["signal"], "TERM");
    assert_eq!(agent["result"], "sent");
    assert!(
        stops
            .iter()
            .any(|s| s["target"] == "pane" && s["result"] == "pane_closed"),
        "{shown}"
    );
    let st = json_of(&h, &["ledger", "status", "--json"]);
    assert_eq!(st["counts"]["queued"], 1);
    assert_eq!(st["counts"]["running"], 2);
    let o = json_of(&h, &["ledger", "stop", &ids[0], "again", "--json"]);
    assert!(
        o["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["result"] != "sent"),
        "{o}"
    );
    for id in &ids[1..] {
        ok(&h, &["ledger", "stop", id, "test teardown"]);
    }
}

#[test]
fn three_checks_without_progress_reap_the_worker_by_its_pid() {
    let mut h = fleet("tl-watch", "exec,stay");
    h.set("HORCH_STOP_GRACE_MS", "2000");
    ok(
        &h,
        &["ledger", "run", "new", "eps", "--heartbeat-every", "1"],
    );
    ok(&h, &["ledger", "auto-spawn", "pause"]);
    let p = ticket(&h, "t0", "# T0\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "codex-terra",
        ],
    );
    let o = h.run(&[
        "spawn",
        "codex-terra",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let id = st["workers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["worker"]["kind"] == "worker")
        .unwrap()["worker"]["worker_id"]
        .as_str()
        .unwrap()
        .to_string();
    let w = wait_for("the agent PID", || {
        let w = worker_json(&h, &id);
        w["agent_started"].is_i64().then_some(w)
    });
    let (pid, started) = (
        w["agent_pid"].as_i64().unwrap() as u32,
        w["agent_started"].as_i64().unwrap() as u64,
    );
    ok_as(&h, &id, &["ledger", "claim"]);
    let mut verdicts = Vec::new();
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(1100));
        let v = json_of(&h, &["ledger", "watch", "--once", "--force", "--json"]);
        verdicts.push(v[0]["verdict"].as_str().unwrap().to_string());
    }
    assert_eq!(verdicts.last().unwrap(), "dead", "{verdicts:?}");
    assert!(
        !horch_core::procid::alive(pid, Some(started)),
        "the agent was stopped"
    );
    let shown = json_of(&h, &["ledger", "show", &id, "--json"]);
    assert_eq!(shown["worker"]["status"], "incomplete");
    let stops = shown["stops"].as_array().unwrap();
    assert!(
        stops.iter().all(|s| s["requested_by"] == "watchdog"),
        "{shown}"
    );
    assert!(stops
        .iter()
        .any(|s| s["target"] == "agent" && s["pid"].as_i64() == Some(pid as i64)));
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "queued");
    let plan = json_of(&h, &["ledger", "plan-workers", "--json"]);
    assert_eq!(plan[0]["replaces"][0], id.as_str(), "{plan}");
    let r = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "codex-terra",
            "--replaces",
            &id,
        ],
    );
    let rid = r.trim().to_string();
    let claim: Value =
        serde_json::from_str(&ok_as(&h, &rid, &["ledger", "claim", "--json"])).unwrap();
    assert_eq!(claim["task"]["seq"], 1);
    assert_eq!(claim["prior"][0]["worker_id"], id.as_str());
    assert_eq!(claim["attempt"], 2);
}

struct WatchdogTeardown {
    agent: std::process::Child,
    locks: PathBuf,
    also: Vec<(u32, u64)>,
}

impl WatchdogTeardown {
    fn kill_started(&mut self, o: &Output) {
        for pid in started_pids(o) {
            if let Some(started) = horch_core::procid::start_time(pid) {
                self.also.push((pid, started));
            }
        }
    }
}

impl Drop for WatchdogTeardown {
    fn drop(&mut self) {
        let locks = std::fs::read_dir(&self.locks).into_iter().flatten();
        locks
            .flatten()
            .for_each(|lock| kill_lock_owner(&lock.path()));
        for &(pid, started) in &self.also {
            horch_core::procid::signal_same(pid, started, 9);
        }
        let _ = self.agent.kill();
        let _ = self.agent.wait();
    }
}

fn kill_lock_owner(lock: &Path) {
    let owner = std::fs::read(lock.join("owner")).unwrap_or_default();
    let v: Value = serde_json::from_slice(&owner).unwrap_or_default();
    if let (Some(pid), Some(started)) = (v["pid"].as_u64(), v["started"].as_u64()) {
        horch_core::procid::signal_same(pid as u32, started, 9);
    }
}

fn watched_run(mut h: Harness) -> (Harness, WatchdogTeardown, Output) {
    h.unset("HORCH_NO_WATCHDOG");
    ok(
        &h,
        &[
            "ledger",
            "run",
            "new",
            "zeta",
            "--check-every",
            "1",
            "--stall-rounds",
            "1000",
        ],
    );
    let p = ticket(&h, "t0", "# T0\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    let w = worker_new(&h, "opus");
    let teardown = WatchdogTeardown {
        agent: std::process::Command::new("/bin/sleep")
            .arg("600")
            .spawn()
            .unwrap(),
        locks: h.root.join("locks"),
        also: Vec::new(),
    };
    horch_core::taskledger::supervisor::agent_started(
        &h.root.join("ledger.sqlite3"),
        &w,
        teardown.agent.id(),
    )
    .unwrap();
    let mut cmd = h.horch(&["ledger", "claim"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert!(
        text(&o).contains("the watchdog of run zeta was not running; started it"),
        "{}",
        text(&o)
    );
    (h, teardown, o)
}

fn started_pids(o: &Output) -> Vec<u32> {
    text(o)
        .split("started it (PID ")
        .skip(1)
        .filter_map(|rest| rest.split(')').next()?.parse().ok())
        .collect()
}

fn lock_holder(
    h: &Harness,
    status: &Value,
) -> Option<horch_core::taskledger::watchdog::LockHolder> {
    let run_id = status["run_id"].as_str().expect("the run id");
    horch_core::taskledger::watchdog::holder(&h.root.join("locks"), run_id)
}

#[test]
fn a_watchdog_that_is_still_starting_is_not_started_twice() {
    let mut h = world("tl-wdog-starting");
    h.set("HORCH_FAULT", "watchdog-start-ms:60000");
    let (h, mut teardown, o) = watched_run(h);
    teardown.kill_started(&o);
    assert_eq!(teardown.also.len(), 1, "{}", text(&o));
    let o = h.run(&["ledger", "auto-spawn", "resume"]);
    teardown.kill_started(&o);
    assert!(out(&o).contains("of run zeta is on"), "{}", text(&o));
    assert!(!text(&o).contains("started it"), "{}", text(&o));
}

#[test]
fn a_dead_watchdog_is_restarted_and_a_second_one_is_refused() {
    let (h, _teardown, _) = watched_run(world("tl-wdog"));
    let run = || json_of(&h, &["ledger", "status", "--json"])["run"].clone();
    let holder = wait_for("the watchdog's lock", || lock_holder(&h, &run()));
    let (pid, started) = (holder.pid, holder.started.unwrap());
    let o = h.run(&["ledger", "watch"]);
    assert!(
        !o.status.success() && text(&o).contains("already runs"),
        "{}",
        text(&o)
    );
    assert!(horch_core::procid::signal_same(pid, started, 9));
    wait_for("the watchdog to end", || {
        (!horch_core::procid::alive(pid, Some(started))).then_some(())
    });
    wait_for("the restart", || {
        let o = h.run(&["ledger", "auto-spawn", "resume"]);
        text(&o).contains("started it").then_some(())
    });
    let h2 = wait_for("the new watchdog's lock", || {
        lock_holder(&h, &run()).filter(|l| l.pid != pid)
    });
    assert!(
        horch_core::procid::signal_same(h2.pid, h2.started.unwrap(), 9),
        "teardown"
    );
}

fn run_of_worker(h: &Harness, run: &str, persona: &str) -> usize {
    json_of(h, &["ledger", "status", "--run", run, "--json"])["workers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["worker"]["persona"] == persona)
        .count()
}

fn second_workspace(h: &Harness) {
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", "second"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

fn queue_for(h: &Harness, env: &[(&str, &str)], run: &str, persona: &str) {
    let file = ticket(
        h,
        &format!("{run}-{persona}"),
        "# Work\n**Check:** `true`\n",
    );
    let file = file.to_string_lossy().into_owned();
    let o = run_env(
        h,
        env,
        &[
            "ledger",
            "add",
            "--file",
            &file,
            "--primary",
            persona,
            "--run",
            run,
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn spawn_run_names_the_run_the_worker_joins() {
    let h = fleet("tl-spawn-run", "default");
    let o = run_env(
        &h,
        &[("HORCH_WORKSPACE_ID", "w2")],
        &["ledger", "run", "new", "a"],
    );
    assert!(o.status.success(), "{}", text(&o));
    ok(&h, &["ledger", "run", "new", "b"]);
    let o = run_env(
        &h,
        &[("HORCH_WORKSPACE_ID", "w9")],
        &spawn_args("w1:p1", &["codex-terra"]),
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("NOTE: this spawn joins no task-ledger run."),
        "{}",
        text(&o)
    );
    assert!(text(&o).contains("Give --run <slug>"), "{}", text(&o));
    assert_eq!(run_of_worker(&h, "a", "codex-terra"), 0);
    assert_eq!(run_of_worker(&h, "b", "codex-terra"), 0);
    queue_for(&h, &[], "b", "codex-terra");
    let o = h.run(&spawn_args("w1:p1", &["codex-terra", "--run", "b"]));
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(run_of_worker(&h, "b", "codex-terra"), 1);
    assert_eq!(run_of_worker(&h, "a", "codex-terra"), 0);
}

#[test]
fn a_spawn_joins_the_run_of_its_own_workspace() {
    let h = fleet("tl-spawn-ws", "default");
    second_workspace(&h);
    ok(&h, &["ledger", "run", "new", "a"]);
    let w2 = [("HORCH_WORKSPACE_ID", "w2")];
    queue_for(&h, &[], "a", "codex-terra");
    let o = run_env(&h, &w2, &spawn_args("w2:p1", &["codex-terra"]));
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains(
            "NOTE: this spawn joins no task-ledger run. Run a (workspace w1) is not of this workspace w2. Give --run <slug> to join it."
        ),
        "{}",
        text(&o)
    );
    assert_eq!(run_of_worker(&h, "a", "codex-terra"), 0);
    let o = run_env(
        &h,
        &w2,
        &spawn_args("w2:p1", &["codex-terra", "--run", "a"]),
    );
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(run_of_worker(&h, "a", "codex-terra"), 1);

    let o = run_env(&h, &w2, &["ledger", "run", "new", "b"]);
    assert!(o.status.success(), "{}", text(&o));
    queue_for(&h, &w2, "b", "opus");
    let o = run_env(&h, &w2, &spawn_args("w2:p1", &["opus"]));
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(run_of_worker(&h, "b", "opus"), 1);
    assert_eq!(run_of_worker(&h, "a", "opus"), 0);
}

#[test]
fn trf_43_a_spawn_with_task_text_refuses_with_the_ledger_task_command() {
    let h = fleet("tl-spawn-text", "default");
    ok(&h, &["ledger", "run", "new", "a"]);
    let o = h.run(&spawn_args("w1:p1", &["codex-terra", "Review src/x.rs"]));
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("horch ledger task 'Review src/x.rs' --persona codex-terra"),
        "{}",
        text(&o)
    );
    assert_eq!(run_of_worker(&h, "a", "codex-terra"), 0);
}

#[test]
fn a_refused_spawn_ends_its_worker_row() {
    let mut h = fleet("tl-refused", "default");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures()
            .join("quota/all-exhausted.json")
            .to_string_lossy(),
    );
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus", &[]);
    let o = h.run(&["spawn", "opus", "--from-pane", "w1:p1", "--no-tile"]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let rows: Vec<&Value> = st["workers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["worker"]["kind"] == "worker")
        .collect();
    assert_eq!(rows.len(), 1, "{st}");
    assert_eq!(rows[0]["worker"]["status"], "launch_failed", "{st}");
    let reason = rows[0]["worker"]["end_reason"].as_str().unwrap();
    assert!(
        reason.starts_with("REFUSED: opus cannot start."),
        "{reason}"
    );
    assert_eq!(plan_line(&h), "opus: spawn 1 (1 can start, 0 on the way).");
}

#[test]
fn a_spawn_of_an_unknown_teammate_leaves_no_live_row() {
    let h = fleet("tl-unknown", "default");
    ok(&h, &["ledger", "run", "new", "a"]);
    let o = h.run(&[
        "spawn",
        "no-such-teammate",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ]);
    assert!(!o.status.success(), "{}", text(&o));
    let st = json_of(&h, &["ledger", "status", "--json"]);
    for w in st["workers"].as_array().unwrap() {
        if w["worker"]["kind"] == "worker" {
            assert_eq!(w["worker"]["status"], "launch_failed", "{st}");
        }
    }
}

#[test]
fn the_watchdog_ends_pre_claim_rows_whose_process_is_gone() {
    let h = world("tl-ghosts");
    ok(&h, &["ledger", "run", "new", "a"]);
    ok(&h, &["ledger", "auto-spawn", "pause"]);
    queue(&h, "01-a", "sonnet-x", &[]);
    let ghost = worker_new(&h, "sonnet-x");
    let ghost2 = worker_new(&h, "sonnet-x");
    ok(
        &h,
        &[
            "ledger",
            "worker",
            "pid",
            &ghost2,
            "--supervisor",
            "99999991",
        ],
    );
    ok(
        &h,
        &["ledger", "worker", "pid", &ghost2, "--agent", "99999992"],
    );
    assert_eq!(
        plan_line(&h),
        "sonnet-x: spawn 0 (1 can start, 2 on the way)."
    );

    ok(&h, &["ledger", "watch", "--once", "--force"]);
    let (st, why) = worker_status(&h, &ghost2);
    assert_eq!(st, "no_task", "{why}");
    assert!(why.contains("supervisor is gone"), "{why}");
    assert_eq!(worker_status(&h, &ghost).0, "spawning");
    assert_eq!(
        plan_line(&h),
        "sonnet-x: spawn 0 (1 can start, 1 on the way)."
    );

    let o = run_env(&h, &[("HORCH_NOW", &later(200))], &["ledger", "status"]);
    let line = out(&o)
        .lines()
        .find(|l| l.contains("spawning"))
        .unwrap_or_default()
        .to_string();
    assert!(line.ends_with("STALE"), "{}", text(&o));
    let before = wakes(&h).len();
    let o = run_env(
        &h,
        &[("HORCH_NOW", &later(200))],
        &["ledger", "watch", "--once", "--force"],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(worker_status(&h, &ghost).0, "launch_failed");
    let new: Vec<String> = wakes(&h).split_off(before);
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(
        new[0].contains("ended before they claimed a task"),
        "{new:?}"
    );
    assert!(new[0].contains("Spawn: sonnet-x x1"), "{new:?}");
    assert_eq!(
        plan_line(&h),
        "sonnet-x: spawn 1 (1 can start, 0 on the way)."
    );
}

#[test]
fn a_live_worker_that_does_not_claim_is_reported_once() {
    let h = world("tl-noclaim");
    ok(
        &h,
        &["ledger", "run", "new", "a", "--heartbeat-stale", "100000"],
    );
    queue(&h, "01-a", "sonnet-x", &[]);
    let id = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "sonnet-x",
            "--pane",
            "w1:p7",
        ],
    )
    .trim()
    .to_string();
    let stand = Stand::new();
    let me = stand.pid();
    ok(&h, &["ledger", "worker", "pid", &id, "--supervisor", &me]);
    ok(&h, &["ledger", "worker", "pid", &id, "--agent", &me]);
    let watch = |at: Option<String>| {
        let env: Vec<(&str, &str)> = at.iter().map(|t| ("HORCH_NOW", t.as_str())).collect();
        let o = run_env(&h, &env, &["ledger", "watch", "--once", "--force"]);
        assert!(o.status.success(), "{}", text(&o));
    };
    watch(Some(later(150)));
    assert_eq!(worker_status(&h, &id).0, "claiming");
    assert!(wakes(&h).is_empty(), "{:?}", wakes(&h));
    watch(Some(later(200)));
    assert_eq!(wakes(&h).len(), 1, "{:?}", wakes(&h));
    watch(Some(later(300)));
    let w = wakes(&h);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("has not claimed a task"), "{w:?}");
    assert!(w[0].contains("pane w1:p7"), "{w:?}");
    assert_eq!(worker_status(&h, &id).0, "claiming");
}

#[test]
fn replacing_a_live_worker_names_the_stop_command() {
    let h = fleet("tl-replaces-live", "default");
    ok(&h, &["ledger", "run", "new", "a"]);
    let live = worker_new(&h, "codex-terra");
    let o = h.run(&spawn_args("w1:p1", &["codex-terra", "--replaces", &live]));
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains(&format!("Run horch ledger stop {live}")),
        "{}",
        text(&o)
    );
}
