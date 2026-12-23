use crate::mail::{fake, pane_lookups, worker_tell, world, Agent};
use crate::watchdog_waits::pinned_worker;
use horch_core::messaging::mail::Mail;
use horch_e2e::harness::{Harness, DEADLINE};
use std::time::Duration;

#[test]
fn g60_missing_registration_still_queues_worker_mail() {
    let h = world("g60-no-orchestrator");
    let o = worker_tell(&h, "NOTE: durable");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("queued, not yet acknowledged"));
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
}
#[test]
fn g62_login_screen_is_detected_before_typing() {
    let mut h = world("g62-login");
    h.set("HORCH_FAKE_SCENARIO", "mail_drop");
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    assert!(create
        .args(["workspace", "create", "--label", "login"])
        .output()
        .unwrap()
        .status
        .success());
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Claude Code\nPlease run /login\n",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    let o = worker_tell(&h, "NOTE: waiting for login");
    assert!(o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("needs /login"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
    let _ = h.run(&["inbox"]);
}

#[test]
fn g62_courier_notifies_once_and_resumes_after_login() {
    use horch_e2e::harness::wait_for;
    let mut h = world("g62-login-resume");
    h.set("HORCH_TEST_MAIL_REDELIVERY_MS", "1");
    fake(&h, &["workspace", "create", "--label", "login"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Please run /login",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    assert!(worker_tell(&h, "NOTE: login mail").status.success());
    wait_for_full_courier_pass(&h);
    let calls = h.calls_of("herdr");
    let notifications = |calls: &[serde_json::Value]| {
        calls
            .iter()
            .filter(|c| c["argv"][0] == "notification")
            .count()
    };
    assert_eq!(notifications(&calls), 1);
    assert!(!calls
        .iter()
        .any(|c| c["argv"][0] == "agent" && c["argv"][1] == "prompt"));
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
        ],
    );
    wait_for("resumed redelivery", || {
        h.calls_of("herdr")
            .iter()
            .any(|c| c["argv"][0] == "agent" && c["argv"][1] == "prompt")
            .then_some(())
    });
    assert_eq!(notifications(&h.calls_of("herdr")), 1);
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
    assert!(h.run(&["inbox"]).status.success());
}

#[test]
fn g60_pinned_two_hour_old_mail_redelivers_and_inbox_stops_courier() {
    use horch_e2e::harness::wait_for;
    let mut h = world("g60-two-hours");
    h.set("HORCH_NOW", "2030-01-01T02:00:00Z");
    fake(&h, &["workspace", "create", "--label", "courier"]);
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
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    let mail = Mail::under(&h.state, "w1");
    mail.enqueue("worker-1", "NOTE: two hours old").unwrap();
    for entry in std::fs::read_dir(mail.dir().join("pending")).unwrap() {
        let path = entry.unwrap().path();
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["created_at"] =
            serde_json::json!({"secs_since_epoch":1893456000u64,"nanos_since_epoch":0});
        std::fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    }
    let mut courier = h
        .horch(&["mail", "courier", "--workspace", "w1"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_for("two-hour redelivery", || {
        h.calls_of("herdr")
            .iter()
            .any(|c| {
                c["argv"][0] == "agent"
                    && c["argv"][1] == "prompt"
                    && c["argv"][3]
                        .as_str()
                        .is_some_and(|s| s.contains("redelivery"))
            })
            .then_some(())
    });
    assert_eq!(mail.pending().unwrap().len(), 1);
    assert!(h.run(&["inbox"]).status.success());
    wait_for("courier exit after acknowledgement", || {
        courier.try_wait().unwrap()
    });
    assert!(mail.pending().unwrap().is_empty());
}

#[cfg(unix)]
fn relay_delivery_case(agent: &str) {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    let mut h = world("g60-relay");
    let short = tempfile::Builder::new()
        .prefix("h60-")
        .tempdir_in("/tmp")
        .unwrap();
    h.state = short.path().to_path_buf();
    if agent == "codex" {
        horch_core::execution::records::SessionLedger::for_project(
            &h.state,
            &h.project.to_string_lossy(),
        )
        .insert(horch_core::execution::legacy::Record {
            record_id: "relay-orchestrator".into(),
            session_id: Some("thread-fleet18".into()),
            agent: "codex".into(),
            tier: "sol".into(),
            model: "gpt-6-sol".into(),
            role: "orchestrator".into(),
            ..Default::default()
        })
        .unwrap();
        h.set("HORCH_RECORD_ID", "relay-orchestrator");
        let mut command = std::process::Command::new(h.bin.join("codex"));
        h.seal(&mut command);
        let mut warm = Agent(
            command
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        let status = horch_e2e::harness::wait_for("sealed Codex fixture startup", || {
            warm.0.try_wait().unwrap()
        });
        assert!(status.success());
    }
    let error_path = h.root.join("relay.stderr");
    let mut relay = h
        .horch(&["channel", "serve", "--agent", agent])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(&error_path).unwrap())
        .spawn()
        .unwrap();
    let mut input = relay.stdin.take().unwrap();
    let mut output = BufReader::new(relay.stdout.take().unwrap());
    writeln!(input,"{}",serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
    input.flush().unwrap();
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    writeln!(
        input,
        "{}",
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    input.flush().unwrap();
    let socket = h.state.join("channels/w1.sock");
    let until = std::time::Instant::now() + DEADLINE;
    while !socket.exists() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    if !socket.exists() {
        let _ = relay.kill();
        let _ = relay.wait();
        panic!(
            "relay did not bind: {}",
            std::fs::read_to_string(&error_path).unwrap()
        );
    }
    let sent = worker_tell(&h, "NOTE: relay is not acknowledgement");
    assert!(
        sent.status.success(),
        "{}",
        String::from_utf8_lossy(&sent.stderr)
    );
    assert!(String::from_utf8_lossy(&sent.stderr).contains("queued, not yet acknowledged"));
    if agent == "claude" {
        line.clear();
        output.read_line(&mut line).unwrap();
        assert!(line.contains("notifications/claude/channel"), "{line}");
    } else {
        assert!(
            h.calls_of("codex").iter().any(|c| c["argv"][0] == "queue"),
            "Codex queue confirmation was not exercised"
        );
    }
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
    assert!(h.run(&["inbox"]).status.success());
    assert!(Mail::under(&h.state, "w1").pending().unwrap().is_empty());
    drop(input);
    assert!(relay.wait().unwrap().success());
}

#[test]
fn g60_ledger_done_and_wake_queue_without_registration_then_courier_delivers() {
    use horch_core::{
        execution::{legacy::Record, records::SessionLedger},
        taskledger::{
            model::{Actor, TaskKind},
            runs::{self, NewRun},
            tasks::{self, NewTask},
            workers::{self, NewWorker},
            Store,
        },
    };
    use horch_e2e::harness::wait_for;
    let mut h = world("g60-ledger-wake").with_git();
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_TEST_MAIL_REDELIVERY_MS", "100");
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    fake(&h, &["workspace", "create", "--label", "wake"]);
    fake(&h, &["pane", "split", "w1:p1", "--direction", "right"]);
    let mut store = Store::open(&db).unwrap();
    let worker = store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &h.project,
                &NewRun {
                    slug: "wakes-on".into(),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            let mut t = NewTask::work("review", "review.md", "codex-terra");
            t.kind = TaskKind::Review;
            let findings = h.root.join("findings.md");
            std::fs::write(
                &findings,
                "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
            )?;
            t.spec_ref = Some(findings.to_string_lossy().into_owned());
            tasks::add(tx, &run, &t, Actor::Orchestrator)?;
            let w = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id,
                    persona: "codex-terra".into(),
                    role: Some("worker-1".into()),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &w, 1, Some(1))?;
            workers::agent_started(tx, &w, 2, Some(2))?;
            tasks::claim(tx, &w)?;
            Ok(w)
        })
        .unwrap();
    drop(store);
    SessionLedger::for_project(&h.state, &h.project.to_string_lossy())
        .insert(Record {
            record_id: "r-g60".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "worker-1".into(),
            task: "review".into(),
            ..Default::default()
        })
        .unwrap();
    let done = h
        .horch(&["ledger", "done", "review complete"])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_ROLE", "worker-1")
        .env("HORCH_RECORD_ID", "r-g60")
        .env("HERDR_PANE_ID", "w1:p2")
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let mail = Mail::under(&h.state, "w1");
    let pending = mail.pending().unwrap();
    assert!(
        pending
            .iter()
            .any(|m| m.from == "horch" && m.text.contains("All tasks are done")),
        "{pending:?}"
    );
    assert!(
        pending
            .iter()
            .any(|m| m.from == "worker-1" && m.text.contains("DONE: review complete")),
        "{pending:?}"
    );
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
            "claude",
        ],
    );
    let registered = h
        .horch(&["register", "orchestrator"])
        .env("HERDR_PANE_ID", "w1:p1")
        .output()
        .unwrap();
    assert!(
        registered.status.success(),
        "{}",
        String::from_utf8_lossy(&registered.stderr)
    );
    wait_for("after-done wake through courier", || {
        h.calls_of("herdr")
            .iter()
            .any(|c| {
                c["argv"][0] == "agent"
                    && c["argv"][3].as_str().is_some_and(|s| {
                        s.contains("All tasks are done") && s.contains("redelivery")
                    })
            })
            .then_some(())
    });
    let inbox = h.run(&["inbox"]);
    assert!(inbox.status.success());
    assert!(String::from_utf8_lossy(&inbox.stdout).contains("All tasks are done"));
}

#[cfg(unix)]
#[test]
fn ledger_done_finds_the_orchestrator_in_a_copied_old_registry() {
    use horch_core::{
        execution::{legacy::Record, records::SessionLedger},
        taskledger::{
            model::{Actor, TaskKind},
            runs::{self, NewRun},
            tasks::{self, NewTask},
            workers::{self, NewWorker},
            Store,
        },
    };
    use std::os::unix::fs::PermissionsExt;
    let mut h = world("p09-ledger-done").with_git();
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NO_WAKE", "1");
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    fake(&h, &["workspace", "create", "--label", "legacy"]);
    fake(&h, &["pane", "split", "w1:p1", "--direction", "right"]);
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
            "claude",
        ],
    );
    let legacy = h.tmp.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("orchestrator.id"), "w1:p1").unwrap();
    std::fs::write(legacy.join("worker-1.id"), "w1:p2").unwrap();
    std::fs::set_permissions(&legacy, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut store = Store::open(&db).unwrap();
    let worker = store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &h.project,
                &NewRun {
                    slug: "legacy".into(),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            let mut t = NewTask::work("review", "review.md", "codex-terra");
            t.kind = TaskKind::Review;
            let findings = h.root.join("findings.md");
            std::fs::write(
                &findings,
                "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
            )?;
            t.spec_ref = Some(findings.to_string_lossy().into_owned());
            tasks::add(tx, &run, &t, Actor::Orchestrator)?;
            let w = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id,
                    persona: "codex-terra".into(),
                    role: Some("worker-1".into()),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &w, 1, Some(1))?;
            workers::agent_started(tx, &w, 2, Some(2))?;
            tasks::claim(tx, &w)?;
            Ok(w)
        })
        .unwrap();
    drop(store);
    SessionLedger::for_project(&h.state, &h.project.to_string_lossy())
        .insert(Record {
            record_id: "r-p09".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "worker-1".into(),
            task: "review".into(),
            ..Default::default()
        })
        .unwrap();

    let done = h
        .horch(&["ledger", "done", "review complete"])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_ROLE", "worker-1")
        .env("HORCH_RECORD_ID", "r-p09")
        .env("HERDR_PANE_ID", "w1:p2")
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{stderr}");
    assert!(!stderr.contains("not used"), "{stderr}");
    let state = h.state.join("herdr-orchestration-w1");
    assert_eq!(
        std::fs::read_to_string(state.join("orchestrator.id")).unwrap(),
        "w1:p1",
        "the first command copies the registry"
    );
    let reported = h.calls_of("herdr").iter().any(|c| {
        c["argv"][0] == "agent"
            && c["argv"][1] == "prompt"
            && c["argv"][2] == "w1:p1"
            && c["argv"][3]
                .as_str()
                .is_some_and(|t| t.contains("DONE: review complete"))
    });
    assert!(
        reported,
        "the report is typed into the copied orchestrator pane"
    );
    assert!(!state.join("worker-1.id").exists());
    assert!(!legacy.join("worker-1.id").exists());
}

fn clock_file_set(path: &std::path::Path, at: &str) {
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, at).unwrap();
    std::fs::rename(temp, path).unwrap();
}
fn prompt_count(h: &Harness) -> usize {
    h.calls_of("herdr")
        .iter()
        .filter(|c| c["argv"][0] == "agent" && c["argv"][1] == "prompt")
        .count()
}
fn wait_for_pane_state_observed(h: &Harness) {
    horch_e2e::harness::wait_for("courier observes pane fixture state", || {
        let calls = h.calls_of("herdr");
        let changed = calls
            .iter()
            .rposition(|c| c["argv"][0] == "pane" && c["argv"][1] == "test-state")?;
        (calls
            .iter()
            .skip(changed + 1)
            .filter(|c| c["argv"][0] == "pane" && c["argv"][1] == "read")
            .count()
            >= 2)
            .then_some(())
    });
}

fn wait_for_pass_after_last_prompt(h: &Harness) {
    horch_e2e::harness::wait_for("courier pass after completed attempt", || {
        let calls = h.calls_of("herdr");
        let last = calls
            .iter()
            .rposition(|c| c["argv"][0] == "agent" && c["argv"][1] == "prompt")?;
        calls
            .iter()
            .skip(last + 1)
            .any(|c| c["argv"][0] == "pane" && c["argv"][1] == "read")
            .then_some(())
    });
}

fn wait_for_full_courier_pass(h: &Harness) {
    let before = pane_lookups(h);
    horch_e2e::harness::wait_for("a full courier pass", || {
        (pane_lookups(h) >= before + 2).then_some(())
    });
}

fn pinned_clock_world(name: &str) -> (Harness, std::path::PathBuf) {
    let mut h = world(name);
    h.set("HORCH_NOW", "2030-01-01T00:00:00Z");
    h.set("HORCH_TEST_MAIL_POLL_MS", "20");
    let clock = h.root.join("clock.txt");
    clock_file_set(&clock, "2030-01-01T00:00:00Z");
    h.set("HORCH_TEST_MAIL_CLOCK_FILE", clock.to_string_lossy());
    (h, clock)
}

#[test]
fn g60_pinned_courier_survives_a_herdr_outage() {
    let (h, _clock) = pinned_clock_world("g60-outage");
    fake(&h, &["workspace", "create", "--label", "resume"]);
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
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    Mail::under(&h.state, "w1")
        .enqueue("worker-1", "NOTE: outage")
        .unwrap();
    let mut courier = Agent(
        h.horch(&["mail", "courier", "--workspace", "w1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for_pane_state_observed(&h);
    let state = std::path::PathBuf::from(format!("{}.state.json", h.log.display()));
    let away = state.with_extension("away");
    std::fs::rename(&state, &away).unwrap();
    let before = h.calls_of("herdr").len();
    horch_e2e::harness::wait_for("courier polls during the outage", || {
        (h.calls_of("herdr").len() >= before + 3).then_some(())
    });
    std::fs::rename(&away, &state).unwrap();
    let after = h.calls_of("herdr").len();
    horch_e2e::harness::wait_for("courier polls after the outage", || {
        (h.calls_of("herdr").len() >= after + 3).then_some(())
    });
    assert!(
        courier.0.try_wait().unwrap().is_none(),
        "the courier must outlive a herdr outage"
    );
}

#[test]
fn g60_pinned_running_courier_skips_busy_and_login_backlog_without_burst() {
    use horch_e2e::harness::wait_for;
    for held in ["busy", "login"] {
        let (h, clock) = pinned_clock_world(&format!("g60-resume-{held}"));
        fake(&h, &["workspace", "create", "--label", "resume"]);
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
                "claude",
            ],
        );
        let mb = h.state.join("herdr-orchestration-w1");
        std::fs::create_dir_all(&mb).unwrap();
        std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
        let mail = Mail::under(&h.state, "w1");
        mail.enqueue("worker-1", "NOTE: no catch-up burst").unwrap();
        for e in std::fs::read_dir(mail.dir().join("pending")).unwrap() {
            let path = e.unwrap().path();
            let mut m: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            m["created_at"] =
                serde_json::json!({"secs_since_epoch":1893456000u64,"nanos_since_epoch":0});
            std::fs::write(path, serde_json::to_vec(&m).unwrap()).unwrap();
        }
        let mut courier = Agent(
            h.horch(&["mail", "courier", "--workspace", "w1"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for_pane_state_observed(&h);
        clock_file_set(&clock, "2030-01-01T00:00:30Z");
        wait_for("courier reads the pinned clock file", || {
            (prompt_count(&h) >= 1).then_some(())
        });
        assert_eq!(
            prompt_count(&h),
            1,
            "courier must read the pinned clock file"
        );
        wait_for_pass_after_last_prompt(&h);
        fake(
            &h,
            &[
                "pane",
                "test-state",
                "w1:p1",
                "--status",
                if held == "busy" { "working" } else { "idle" },
                "--text",
                if held == "login" {
                    "Please run /login"
                } else {
                    "Working"
                },
            ],
        );
        wait_for_pane_state_observed(&h);
        clock_file_set(&clock, "2030-01-01T02:00:00Z");
        wait_for_full_courier_pass(&h);
        assert_eq!(prompt_count(&h), 1);
        fake(
            &h,
            &[
                "pane",
                "test-state",
                "w1:p1",
                "--status",
                "done",
                "--text",
                "Ready",
            ],
        );
        wait_for("single resumed retry", || {
            (prompt_count(&h) >= 2).then_some(())
        });
        wait_for_full_courier_pass(&h);
        assert_eq!(
            prompt_count(&h),
            2,
            "missed retries must not burst after {held}"
        );
        clock_file_set(&clock, "2030-01-01T02:14:59Z");
        wait_for_full_courier_pass(&h);
        assert_eq!(prompt_count(&h), 2);
        clock_file_set(&clock, "2030-01-01T02:15:00Z");
        wait_for("fifteen-minute digest", || {
            (prompt_count(&h) >= 3).then_some(())
        });
        assert_eq!(prompt_count(&h), 3);
        assert!(h.run(&["inbox"]).status.success());
        wait_for("courier acknowledges and exits", || {
            courier.0.try_wait().unwrap()
        });
    }
}

#[cfg(unix)]
#[test]
fn g60_claude_relay_notification_stays_pending_until_inbox() {
    relay_delivery_case("claude");
}
#[cfg(unix)]
#[test]
fn g60_codex_queue_confirmation_stays_pending_until_inbox() {
    relay_delivery_case("codex");
}

#[test]
fn g60_plain_done_and_tell_without_registration_arrive_after_late_registration() {
    use horch_core::execution::{legacy::Record, records::SessionLedger};
    use horch_e2e::harness::wait_for;
    let mut h = world("g60-plain-done");
    h.set("HORCH_TEST_MAIL_REDELIVERY_MS", "50");
    fake(&h, &["workspace", "create", "--label", "plain-done"]);
    fake(&h, &["pane", "split", "w1:p1", "--direction", "right"]);
    SessionLedger::for_project(&h.state, &h.project.to_string_lossy())
        .insert(Record {
            record_id: "plain-worker".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "worker-1".into(),
            task: "plain work".into(),
            ..Default::default()
        })
        .unwrap();
    let sent = worker_tell(&h, "NOTE: before registration");
    assert!(sent.status.success());
    assert!(
        String::from_utf8_lossy(&sent.stderr).contains("redelivered until horch inbox reads it")
    );
    let done = h
        .horch(&["done", "plain work complete"])
        .env("HORCH_ROLE", "worker-1")
        .env("HORCH_RECORD_ID", "plain-worker")
        .env("HERDR_PANE_ID", "w1:p2")
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let mail = Mail::under(&h.state, "w1");
    assert_eq!(mail.pending().unwrap().len(), 2);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "done",
            "--agent",
            "claude",
        ],
    );
    let registered = h
        .horch(&["register", "orchestrator"])
        .env("HERDR_PANE_ID", "w1:p1")
        .output()
        .unwrap();
    assert!(registered.status.success());
    wait_for("both reports redelivered after registration", || {
        let calls = h.calls_of("herdr");
        let typed: Vec<_> = calls
            .iter()
            .filter(|c| {
                c["argv"][0] == "agent"
                    && c["argv"][3]
                        .as_str()
                        .is_some_and(|s| s.contains("redelivery"))
            })
            .collect();
        (typed.iter().any(|c| {
            c["argv"][3]
                .as_str()
                .unwrap()
                .contains("NOTE: before registration")
        }) && typed.iter().any(|c| {
            c["argv"][3]
                .as_str()
                .unwrap()
                .contains("DONE: plain work complete")
        }))
        .then_some(())
    });
    assert!(h.run(&["inbox"]).status.success());
    assert!(mail.pending().unwrap().is_empty());
}

#[test]
fn g62_ledger_wake_uses_run_workspace_and_records_login_queue_cause() {
    let (mut h, store, run, worker, _agent) = pinned_worker("g62-wake-login");
    h.unset("HORCH_NO_WAKE");
    h.set("HORCH_WORKSPACE_ID", "conflicting-workspace");
    fake(&h, &["workspace", "create", "--label", "login-wake"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Please run /login",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    let findings = h.root.join("findings.md");
    std::fs::write(
        &findings,
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
    )
    .unwrap();
    store
        .conn()
        .execute(
            "UPDATE tasks SET kind='review',spec_ref=?2 WHERE current_worker_id=?1",
            [&worker, &findings.to_string_lossy().into_owned()],
        )
        .unwrap();
    let done = h
        .horch(&["ledger", "done", "review complete"])
        .env("HORCH_WORKER_ID", &worker)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let pending = Mail::under(&h.state, "w1").pending().unwrap();
    assert!(pending
        .iter()
        .any(|m| m.from == "horch" && m.text.contains("All tasks are done")));
    assert!(Mail::under(&h.state, "conflicting-workspace")
        .pending()
        .unwrap()
        .is_empty());
    let note:String=store.conn().query_row("SELECT text FROM events WHERE run_id=?1 AND kind='woke' ORDER BY event_id DESC LIMIT 1",[&run.run_id],|r|r.get(0)).unwrap();
    assert!(
        note.contains("queued, not yet acknowledged") && note.contains("needs /login"),
        "{note}"
    );
    let notifications = horch_e2e::harness::wait_for("login notification", || {
        let found: Vec<_> = h
            .calls_of("herdr")
            .into_iter()
            .filter(|c| c["argv"][0] == "notification")
            .collect();
        (!found.is_empty()).then_some(found)
    });
    assert_eq!(notifications.len(), 1);
    let args = notifications[0]["argv"].as_array().unwrap();
    assert!(args[2].as_str().unwrap().contains("/login"));
    let body = args.windows(2).find(|a| a[0] == "--body").unwrap()[1]
        .as_str()
        .unwrap();
    assert!(body.contains("orchestrator") && body.contains("/login"));
    assert_eq!(prompt_count(&h), 0);
    assert!(h
        .horch(&["inbox"])
        .env("HORCH_WORKSPACE_ID", "w1")
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn g60_optional_question_projection_error_does_not_abort_courier_startup() {
    let mut h = world("g60-broken-projection");
    let db = h.root.join("broken.sqlite3");
    std::fs::write(&db, "not sqlite").unwrap();
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    let o = worker_tell(&h, "QUESTION: still durable");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
    let gone = Mail::to_role(&h.state, "w1", "gone-worker");
    for pass in ["the first pass", "a later pass"] {
        gone.enqueue("horch", "NOTE: nobody reads this").unwrap();
        horch_e2e::harness::wait_for(&format!("{pass} of the courier"), || {
            gone.pending().unwrap().is_empty().then_some(())
        });
    }
    assert_eq!(Mail::under(&h.state, "w1").pending().unwrap().len(), 1);
}
