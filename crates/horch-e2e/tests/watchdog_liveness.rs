#![cfg(unix)]

use horch_core::taskledger::watchdog;
use horch_core::taskledger::{
    model::Actor,
    runs::{self, NewRun, Run},
    tasks::{self, NewTask},
    workers::{self, NewWorker},
    Store,
};
use horch_e2e::harness::{Harness, DEADLINE};

const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15;

struct Agent(std::process::Child);
impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn fake(h: &Harness, args: &[&str]) {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    let o = cmd.args(args).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn pinned_worker(name: &str) -> (Harness, Store, Run, String, Agent) {
    let mut h = Harness::new(name);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_FAKE_SCENARIO", "stay");
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    let mut cmd = std::process::Command::new(h.bin.join("codex"));
    h.seal(&mut cmd);
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let agent = Agent(child);
    let started = horch_e2e::harness::wait_for("fixture agent identity", || {
        horch_core::procid::start_time(pid)
    });
    let mut store = Store::open(&db).unwrap();
    let (run, worker) = store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &h.project,
                &NewRun {
                    slug: "pinned".into(),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            tasks::add(
                tx,
                &run,
                &NewTask::work("author", "author.md", "pi-worker"),
                Actor::Orchestrator,
            )?;
            let w = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "pi-worker".into(),
                    role: Some("worker-1".into()),
                    harness: Some("pi".into()),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &w, 1, Some(1))?;
            workers::agent_started(tx, &w, pid, Some(started))?;
            tasks::claim(tx, &w)?;
            Ok((run, w))
        })
        .unwrap();
    store
        .conn()
        .execute(
            "UPDATE workers SET pane_id='w1:p1', claimed_at='2030-01-01T00:00:00Z',
             last_progress_at='2030-01-01T00:00:00Z' WHERE worker_id=?1",
            [&worker],
        )
        .unwrap();
    (h, store, run, worker, agent)
}

fn pinned_check(h: &Harness, run: &Run, at: &str) -> serde_json::Value {
    let o = h
        .horch(&[
            "ledger",
            "watch",
            "--run",
            &run.run_id,
            "--once",
            "--force",
            "--json",
        ])
        .env("HORCH_NOW", at)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()[0].clone()
}

fn wakes(store: &Store, run: &Run) -> Vec<String> {
    let mut stmt = store
        .conn()
        .prepare("SELECT text FROM events WHERE run_id = ?1 AND kind = 'woke' ORDER BY event_id")
        .unwrap();
    stmt.query_map([&run.run_id], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn a_busy_pi_worker_with_no_timer_is_kept_until_the_cap_then_one_suspect_wake_then_reaped() {
    let (h, store, run, worker, _agent) = pinned_worker("wd203-busy-pi");
    fake(&h, &["workspace", "create", "--label", "busy"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "running a long migration test",
            "--status",
            "working",
            "--agent",
            "pi",
        ],
    );
    for m in 1..=6 {
        let c = pinned_check(
            &h,
            &run,
            &format!("2030-01-01T{:02}:{:02}:00Z", m / 6, (m % 6) * 10),
        );
        assert_eq!(c["verdict"], "proxy_checkin", "check {m}: {c}");
        let note = c["note"].as_str().unwrap();
        assert!(
            note.contains("no timer format for harness pi; no transcript"),
            "{note}"
        );
    }
    assert!(wakes(&store, &run).is_empty(), "{:?}", wakes(&store, &run));
    let c = pinned_check(&h, &run, "2030-01-01T01:10:00Z");
    assert_eq!(c["verdict"], "suspect", "{c}");
    let w = wakes(&store, &run);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("worker-1") && w[0].contains("pane w1:p1"),
        "{}",
        w[0]
    );
    let c = pinned_check(&h, &run, "2030-01-01T01:20:00Z");
    assert_eq!(c["verdict"], "dead", "{c}");
    assert_eq!(
        workers::get(store.conn(), &worker).unwrap().status,
        "incomplete"
    );
    let w = wakes(&store, &run);
    assert_eq!(
        w.iter().filter(|b| b.contains("may be stuck")).count(),
        1,
        "{w:?}"
    );
}

fn idle_pane(h: &Harness) {
    fake(h, &["workspace", "create", "--label", "idle"]);
    fake(h, &["pane", "test-state", "w1:p1", "--status", "idle"]);
}

fn held_wakes_with(store: &Store, words: &str) -> usize {
    store
        .conn()
        .query_row(
            "SELECT count(*) FROM outbox WHERE event = 'held' AND instr(text, ?1) > 0",
            [words],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn a_damaged_question_file_stops_no_check_and_reaps_no_live_worker() {
    let (h, store, run, worker, _agent) = pinned_worker("wd843-bad-question");
    idle_pane(&h);
    let questions = h.state.join("mail").join("w1").join("questions");
    std::fs::create_dir_all(&questions).unwrap();
    let damaged = questions.join("damaged.json");
    std::fs::write(&damaged, "{").unwrap();
    let status = || workers::get(store.conn(), &worker).unwrap().status;

    let verdicts = ["00:10", "00:20", "00:30"]
        .map(|at| pinned_check(&h, &run, &format!("2030-01-01T{at}:00Z"))["verdict"].clone());

    assert_eq!(verdicts, ["no_progress", "no_progress", "dead"]);
    assert_eq!(
        status(),
        "working",
        "its open question can be the damaged one"
    );
    assert_eq!(held_wakes_with(&store, questions.to_str().unwrap()), 1);

    std::fs::remove_file(&damaged).unwrap();
    pinned_check(&h, &run, "2030-01-01T00:40:00Z");
    assert_eq!(status(), "incomplete", "the questions are known again");
}

#[test]
fn a_damaged_policy_file_wakes_the_orchestrator_once() {
    let (h, mut store, run, _worker, _agent) = pinned_worker("wd843-bad-policy");
    idle_pane(&h);
    let second = NewTask::work("second", "second.md", "pi-worker");
    store
        .immediate(|tx| tasks::add(tx, &run, &second, Actor::Orchestrator))
        .unwrap();
    std::fs::write(h.state.join("policy.json"), "{").unwrap();

    pinned_check(&h, &run, "2030-01-01T00:10:00Z");
    pinned_check(&h, &run, "2030-01-01T00:11:00Z");

    assert_eq!(held_wakes_with(&store, "policy.json"), 1);
}

fn watchdog_world(name: &str) -> (Harness, String) {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.unset("HORCH_NO_WATCHDOG");
    let o = h.run(&["ledger", "run", "new", "zeta"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let store = Store::open(&db).unwrap();
    let id: String = store
        .conn()
        .query_row("SELECT run_id FROM runs WHERE slug = 'zeta'", [], |r| {
            r.get(0)
        })
        .unwrap();
    (h, id)
}

fn locks(h: &Harness) -> std::path::PathBuf {
    h.root.join("locks")
}

struct Watchdog {
    pid: u32,
    started: u64,
    ended: std::sync::mpsc::Receiver<std::process::ExitStatus>,
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        horch_core::procid::signal_same(self.pid, self.started, SIGKILL);
    }
}

fn start_watchdog(h: &Harness, run_id: &str) -> Watchdog {
    start_watchdog_of(h, run_id, &Harness::horch_bin())
}

fn start_watchdog_of(h: &Harness, run_id: &str, bin: &std::path::Path) -> Watchdog {
    let mut cmd = std::process::Command::new(bin);
    h.seal(&mut cmd);
    let mut child = cmd
        .args(["ledger", "watch", "--run", run_id])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (tx, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait().unwrap());
    });
    let started = horch_e2e::harness::wait_for("the watchdog's identity", || {
        horch_core::procid::start_time(pid)
    });
    horch_e2e::harness::wait_for("the watchdog's lock and binary record", || {
        watchdog::holder(&locks(h), run_id).filter(|w| w.pid == pid && w.exe.is_some())
    });
    Watchdog {
        pid,
        started,
        ended,
    }
}

fn stop_watchdog(h: &Harness, run_id: &str) {
    if let Some(w) = watchdog::holder(&locks(h), run_id) {
        horch_core::procid::signal_same(w.pid, w.started.unwrap(), SIGKILL);
    }
}

#[test]
fn a_watchdog_of_another_build_is_stopped_by_pid_and_replaced() {
    let (h, run_id) = watchdog_world("wd216-other-build");
    let old = start_watchdog(&h, &run_id);
    let other = horch_core::exeid::ExeIdentity {
        path: "/old/bin/horch".into(),
        len: 1,
        mtime_ns: 1,
    };
    std::fs::write(
        locks(&h).join(format!("watchdog-{run_id}.lock/exe")),
        serde_json::to_vec(&other).unwrap(),
    )
    .unwrap();
    let o = h.run(&["ledger", "auto-spawn", "resume"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("restarted the watchdog of run zeta")
            && err.contains(&format!("PID {} ran another build", old.pid)),
        "{err}"
    );
    old.ended
        .recv_timeout(DEADLINE)
        .expect("the old watchdog was stopped");
    let new = horch_e2e::harness::wait_for("the new watchdog", || {
        watchdog::holder(&locks(&h), &run_id).filter(|w| w.pid != old.pid && w.exe.is_some())
    });
    assert_eq!(
        new.exe,
        horch_core::exeid::exe_identity(&Harness::horch_bin()),
        "the new watchdog runs this build"
    );
    stop_watchdog(&h, &run_id);
}

fn watchdog_with_a_round_each_second(name: &str) -> (Harness, Watchdog, std::path::PathBuf) {
    let (h, run_id) = watchdog_world(name);
    let db = h.root.join("ledger.sqlite3");
    let store = Store::open(&db).unwrap();
    store
        .conn()
        .execute("UPDATE runs SET check_every_s = 10", [])
        .unwrap();
    drop(store);
    let w = start_watchdog(&h, &run_id);
    (h, w, db)
}

fn put_another_file_at(path: &std::path::Path, text: &str) {
    let new = path.with_extension("new");
    std::fs::write(&new, text).unwrap();
    std::fs::rename(&new, path).unwrap();
}

#[test]
fn a_watchdog_ends_with_exit_0_when_its_ledger_file_is_deleted() {
    let (_h, w, db) = watchdog_with_a_round_each_second("wd937-ledger-deleted");
    std::fs::remove_file(&db).unwrap();
    let ended = w.ended.recv_timeout(DEADLINE).expect("the watchdog ends");
    assert_eq!(ended.code(), Some(0));
    assert!(!db.exists(), "the watchdog made its ledger again");
}

#[test]
fn a_watchdog_ends_and_keeps_the_file_that_replaced_its_ledger() {
    let (h, w, db) = watchdog_with_a_round_each_second("wd937-ledger-replaced");
    let log = h.root.join("ledger.sqlite3-wal");
    put_another_file_at(&log, "the log of another ledger");
    put_another_file_at(&db, "another ledger");
    let ended = w.ended.recv_timeout(DEADLINE).expect("the watchdog ends");
    assert_eq!(ended.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&db).unwrap(), "another ledger");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "the log of another ledger"
    );
}

#[test]
fn a_watchdog_of_this_build_is_left_alone() {
    let (h, run_id) = watchdog_world("wd216-same-build");
    let w = start_watchdog(&h, &run_id);
    let o = h.run(&["ledger", "auto-spawn", "resume"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!err.contains("restarted the watchdog"), "{err}");
    assert!(w
        .ended
        .recv_timeout(std::time::Duration::from_millis(500))
        .is_err());
    assert!(horch_core::procid::alive(w.pid, Some(w.started)));
    assert_eq!(watchdog::holder(&locks(&h), &run_id).unwrap().pid, w.pid);
    stop_watchdog(&h, &run_id);
}

fn install_copy(h: &Harness, path: &std::path::Path, mtime: std::time::SystemTime) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let tmp = h.root.join("horch.download");
    std::fs::copy(Harness::horch_bin(), &tmp).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&tmp)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    let warmed =
        horch_e2e::harness::warm(std::process::Command::new(&tmp).arg("--version")).unwrap();
    assert!(warmed.status.success(), "warming {} failed", tmp.display());
    std::fs::rename(&tmp, path).unwrap();
}

#[test]
fn a_watchdog_of_another_path_stays_until_its_own_binary_is_replaced() {
    let (h, run_id) = watchdog_world("wd216-other-path");
    let other = h.root.join("other-bin").join("horch");
    let day = std::time::Duration::from_secs(24 * 3600);
    install_copy(&h, &other, std::time::SystemTime::now() - day);
    let old = start_watchdog_of(&h, &run_id, &other);
    let other_id = horch_core::exeid::exe_identity(&other).unwrap();
    assert_eq!(
        watchdog::holder(&locks(&h), &run_id).unwrap().exe.as_ref(),
        Some(&other_id)
    );
    for _ in 0..2 {
        let o = h.run(&["ledger", "auto-spawn", "resume"]);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!err.contains("restarted the watchdog"), "{err}");
    }
    assert!(old
        .ended
        .recv_timeout(std::time::Duration::from_millis(500))
        .is_err());
    assert_eq!(watchdog::holder(&locks(&h), &run_id).unwrap().pid, old.pid);
    install_copy(&h, &other, std::time::SystemTime::now());
    let running = horch_core::exeid::exe_identity(&Harness::horch_bin()).unwrap();
    let o = h.run(&["ledger", "auto-spawn", "resume"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains(&format!(
            "restarted the watchdog of run zeta on {}: PID {} ran another build of horch",
            running.path, old.pid
        )),
        "{err}"
    );
    old.ended
        .recv_timeout(DEADLINE)
        .expect("the old watchdog was stopped");
    let new = horch_e2e::harness::wait_for("the new watchdog", || {
        watchdog::holder(&locks(&h), &run_id).filter(|w| w.pid != old.pid && w.exe.is_some())
    });
    assert_eq!(new.exe, Some(running));
    stop_watchdog(&h, &run_id);
}

#[test]
fn a_sigterm_during_a_reap_lets_the_reap_finish() {
    let (mut h, store, run, worker, _fake) = pinned_worker("wd216-term-mid-reap");
    h.set("HORCH_STOP_GRACE_MS", "8000");
    fake(&h, &["workspace", "create", "--label", "w1"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "idle",
            "--agent",
            "pi",
        ],
    );
    let got_term = h.root.join("got-term");
    let mut agent = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(format!(
            "trap 'touch {}' TERM; while :; do sleep 1; done",
            got_term.display()
        ))
        .stdin(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let agent_pid = agent.id();
    let agent_started = horch_e2e::harness::wait_for("the agent's identity", || {
        horch_core::procid::start_time(agent_pid)
    });
    let (tx, agent_ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = agent.wait();
        let _ = tx.send(());
    });
    store
        .conn()
        .execute(
            "UPDATE runs SET check_every_s = 1 WHERE run_id = ?1",
            [&run.run_id],
        )
        .unwrap();
    store
        .conn()
        .execute(
            &format!(
                "UPDATE workers SET agent_pid = {agent_pid}, agent_started = {agent_started},
                 stall_rounds = 2,
                 claimed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour'),
                 last_progress_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour')
                 WHERE worker_id = ?1"
            ),
            [&worker],
        )
        .unwrap();
    let w = start_watchdog(&h, &run.run_id);
    horch_e2e::harness::wait_for("the reap's TERM to the agent", || {
        got_term.exists().then_some(())
    });
    assert!(horch_core::procid::signal_same(w.pid, w.started, SIGTERM));
    assert!(
        agent_ended.try_recv().is_err(),
        "the SIGTERM came inside the stop grace"
    );
    agent_ended
        .recv_timeout(DEADLINE)
        .expect("the reap went on and killed the agent");
    w.ended
        .recv_timeout(DEADLINE)
        .expect("the watchdog ended after its pass");
    let mut stmt = store
        .conn()
        .prepare("SELECT target, result FROM stops WHERE worker_id = ?1 ORDER BY rowid")
        .unwrap();
    let steps: Vec<(String, String)> = stmt
        .query_map([&worker], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        steps.contains(&("pane".to_string(), "pane_closed".to_string())),
        "the reap closed the pane: {steps:?}"
    );
}

#[test]
fn install_restarts_the_watchdog_of_an_active_run_on_the_installed_binary() {
    let (h, run_id) = watchdog_world("wd216-install");
    let old = start_watchdog(&h, &run_id);
    let dir = h.root.join("installed-bin");
    let o = h.run(&["install", "--dir", &dir.to_string_lossy()]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let installed = dir.join(Harness::horch_bin().file_name().unwrap());
    assert!(
        out.contains(&format!(
            "restarted the watchdog of run zeta on {}: PID {} ran another build of horch",
            installed.display(),
            old.pid
        )),
        "{out}"
    );
    old.ended
        .recv_timeout(DEADLINE)
        .expect("the old watchdog was stopped");
    let new = horch_e2e::harness::wait_for("the new watchdog", || {
        watchdog::holder(&locks(&h), &run_id).filter(|w| w.pid != old.pid && w.exe.is_some())
    });
    assert_eq!(new.exe, horch_core::exeid::exe_identity(&installed));
    stop_watchdog(&h, &run_id);
}

fn mail_in(h: &Harness, workspace: &str) -> Vec<String> {
    horch_core::messaging::mail::Mail::under(&h.state, workspace)
        .pending()
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.text)
        .collect()
}

#[test]
fn a_wake_from_another_workspace_goes_to_the_runs_workspace() {
    let (mut h, store, run, _worker, _agent) = pinned_worker("wd218-wake-target");
    h.unset("HORCH_NO_WAKE");
    fake(&h, &["workspace", "create", "--label", "w1"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "idle",
            "--agent",
            "pi",
        ],
    );
    let o = h
        .horch(&[
            "ledger",
            "watch",
            "--run",
            &run.run_id,
            "--once",
            "--force",
            "--json",
        ])
        .env("HORCH_NOW", "2030-01-01T00:10:00Z")
        .env("HORCH_WORKSPACE_ID", "w2")
        .env("HORCH_ROLE", "sonnet-2")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let c = &serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()[0];
    assert_eq!(c["verdict"], "no_progress", "{c}");
    let w = wakes(&store, &run);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("the run's workspace w1"), "{}", w[0]);
    assert!(
        mail_in(&h, "w1")
            .iter()
            .any(|m| m.contains("worker-1") && m.contains("shows no progress")),
        "{:?}",
        mail_in(&h, "w1")
    );
    assert!(mail_in(&h, "w2").is_empty(), "{:?}", mail_in(&h, "w2"));
}

#[test]
fn a_watchdog_started_from_another_workspace_wakes_the_runs_workspace() {
    let (mut h, store, run, worker, _agent) = pinned_worker("wd218-detached");
    h.unset("HORCH_NO_WAKE");
    h.unset("HORCH_NO_WATCHDOG");
    fake(&h, &["workspace", "create", "--label", "w1"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "idle",
            "--agent",
            "pi",
        ],
    );
    store
        .conn()
        .execute(
            "UPDATE runs SET check_every_s = 1 WHERE run_id = ?1",
            [&run.run_id],
        )
        .unwrap();
    store
        .conn()
        .execute(
            "UPDATE workers SET claimed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour'),
             last_progress_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour') WHERE worker_id = ?1",
            [&worker],
        )
        .unwrap();
    std::fs::create_dir_all(h.state.join("herdr-orchestration-w1")).unwrap();
    let pane_tmp = h.state.join("tmp").join("sonnet-2");
    std::fs::create_dir_all(&pane_tmp).unwrap();
    let o = h
        .horch(&["ledger", "auto-spawn", "resume", "--run", "pinned"])
        .env("HORCH_WORKSPACE_ID", "w2")
        .env("HORCH_ROLE", "sonnet-2")
        .env("HORCH_WORKER_ID", "w2-worker")
        .env("HERDR_PANE_ID", "p_9")
        .env("TMPDIR", &pane_tmp)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("the watchdog of run pinned was not running; started it"),
        "{err}"
    );
    std::fs::remove_dir_all(&pane_tmp).unwrap();
    horch_e2e::harness::wait_for("the stall wake in w1", || {
        mail_in(&h, "w1")
            .iter()
            .any(|m| m.contains("worker-1") && m.contains("shows no progress"))
            .then_some(())
    });
    assert!(mail_in(&h, "w2").is_empty(), "{:?}", mail_in(&h, "w2"));
    let w = wakes(&store, &run);
    assert!(
        w.iter().all(|b| b.contains("the run's workspace w1")),
        "{w:?}"
    );
    stop_watchdog(&h, &run.run_id);
}

#[test]
fn a_detached_watchdog_does_not_inherit_the_starting_panes_workspace() {
    let (mut h, store, run, worker, _agent) = pinned_worker("wd218-no-workspace");
    h.unset("HORCH_NO_WAKE");
    h.unset("HORCH_NO_WATCHDOG");
    h.unset("HORCH_WORKSPACE_ID");
    fake(&h, &["workspace", "create", "--label", "w1"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "idle",
            "--agent",
            "pi",
        ],
    );
    store
        .conn()
        .execute(
            "UPDATE runs SET check_every_s = 1, workspace_id = NULL WHERE run_id = ?1",
            [&run.run_id],
        )
        .unwrap();
    store
        .conn()
        .execute(
            "UPDATE workers SET claimed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour'),
             last_progress_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour') WHERE worker_id = ?1",
            [&worker],
        )
        .unwrap();
    let o = h
        .horch(&["ledger", "auto-spawn", "resume", "--run", "pinned"])
        .env("HORCH_WORKSPACE_ID", "w2")
        .env("HORCH_ROLE", "sonnet-2")
        .env("HORCH_WORKER_ID", "w2-worker")
        .env("HERDR_PANE_ID", "p_9")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("the watchdog of run pinned was not running; started it"),
        "{err}"
    );
    let w = horch_e2e::harness::wait_for("the stall wake", || {
        let w = wakes(&store, &run);
        (!w.is_empty()).then_some(w)
    });
    stop_watchdog(&h, &run.run_id);
    assert!(
        w[0].contains("the run has no workspace") && w[0].contains("worker-1"),
        "{w:?}"
    );
    assert!(mail_in(&h, "w2").is_empty(), "{:?}", mail_in(&h, "w2"));
}

#[test]
fn a_run_made_outside_herdr_names_the_claim_and_a_plan_records_no_workspace() {
    let mut h = Harness::new("wd218-run-new").with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h.unset("HORCH_WORKSPACE_ID");
    h.unset("HERDR_PANE_ID");
    let o = h.run(&["ledger", "run", "new", "auth"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("warning: run auth has no workspace")
            && err.contains("Run horch ledger run claim auth in the orchestrator pane"),
        "{err}"
    );
    let workspace = || -> Option<String> {
        Store::open(&db)
            .unwrap()
            .conn()
            .query_row(
                "SELECT workspace_id FROM runs WHERE slug = 'auth'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(workspace(), None);
    for role in [None, Some("sonnet-2")] {
        let mut plan = h.horch(&["ledger", "plan-workers"]);
        plan.env("HORCH_WORKSPACE_ID", "w1")
            .env("HERDR_PANE_ID", "p_1")
            .envs(role.map(|r| ("HORCH_ROLE", r)));
        let o = plan.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(workspace(), None, "a read by {role:?} wrote the workspace");
    }
}
