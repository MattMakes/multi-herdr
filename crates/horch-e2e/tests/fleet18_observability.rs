use horch_core::compaction::jobfile;
use horch_core::execution::store::{ExecutionStore, STATE_DB};
use horch_e2e::harness::{fixtures, wait_for as wait, Harness};
use horch_e2e::process::{commands_with_environment, processes};
use serde_json::json;

fn out(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn g49_offline_stale_cache_survives_age_pipe_and_no_update() {
    let mut h = Harness::new("g49-stale");
    std::fs::write(h.state.join("self-check.json"), json!({"checked_at":"2020-01-01T00:00:00Z","latest_tag":"v99.0.0","html_url":"https://example.invalid/release"}).to_string()).unwrap();
    let api = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    api.set_nonblocking(true).unwrap();
    h.set(
        "HORCH_RELEASE_API",
        format!("http://{}", api.local_addr().unwrap()),
    );
    h.run(&["inbox"]);
    let o = h.run(&["inbox"]);
    assert_eq!(err(&o).matches("stale horch").count(), 1, "{}", err(&o));
    assert_eq!(
        api.accept().map(drop).map_err(|e| e.kind()),
        Err(std::io::ErrorKind::WouldBlock),
        "inbox called the release API"
    );
    h.set("HORCH_NO_SELF_CHECK", "1");
    assert!(!err(&h.run(&["inbox"])).contains("stale horch"));
}

#[test]
fn g51_sessions_filter_workspace_live_role_and_indent_summary() {
    let mut h = Harness::new("g51-sessions");
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    for (id, role, workspace) in [("r1", "sonnet-1", "w1"), ("r2", "sonnet-2", "w2")] {
        ledger
            .start(horch_core::execution::legacy::Record {
                record_id: id.into(),
                agent: "claude".into(),
                tier: "sonnet".into(),
                model: "sonnet".into(),
                role: role.into(),
                session_id: Some(id.into()),
                task: "first\nsecond\nthird".into(),
                ..Default::default()
            })
            .unwrap();
        ledger
            .update(|rows| {
                rows.iter_mut()
                    .find(|r| r.record_id == id)
                    .unwrap()
                    .workspace_id = Some(workspace.into());
                Ok(())
            })
            .unwrap();
    }
    h.set("HORCH_WORKSPACE_ID", "w1");
    let o = h.run(&["sessions", "--json"]);
    assert!(o.status.success(), "{}", err(&o));
    let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{}", out(&o));
    assert_eq!(rows[0]["record_id"], "r1");
    let o = h.run(&[
        "sessions",
        "--all-workspaces",
        "--role",
        "sonnet-2",
        "--live",
        "--json",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["record_id"], "r2");
    let text = out(&h.run(&["sessions"]));
    assert!(
        text.contains("  task: first\n        second\n        third"),
        "{text}"
    );
}

#[test]
fn g51_sessions_points_to_ledger_status_only_for_the_callers_active_run() {
    let mut h = Harness::new("g51-pointer").with_git();
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_WORKSPACE_ID", "w1");
    assert!(!out(&h.run(&["sessions"])).contains("horch ledger status"));
    let o = h.run(&["ledger", "run", "new", "review"]);
    assert!(o.status.success(), "{}", err(&o));
    let text = out(&h.run(&["sessions"]));
    assert_eq!(
        text.lines().last(),
        Some("Active task-ledger run: horch ledger status"),
        "{text}"
    );
    h.set("HORCH_WORKSPACE_ID", "w2");
    assert!(!out(&h.run(&["sessions"])).contains("horch ledger status"));
}

#[test]
fn g54_doctor_warns_on_proxy_host() {
    let mut h = Harness::new("g54-proxy");
    h.set("HORCH_FAULT", "delivery-probe-ms:100");
    h.set("ANTHROPIC_BASE_URL", "https://proxy.example.invalid/v1");
    let o = h.run(&["doctor"]);
    assert!(o.status.success(), "{}", err(&o));
    let text = format!("{}{}", out(&o), err(&o));
    assert!(
        text.contains("proxy.example.invalid") && text.contains("cut short"),
        "{text}"
    );
    h.unset("ANTHROPIC_BASE_URL");
    let no_override = h.run(&["doctor"]);
    assert!(!format!("{}{}", out(&no_override), err(&no_override)).contains("cut short"));
    h.set("ANTHROPIC_BASE_URL", "https://api.anthropic.com");
    assert!(
        !format!("{}{}", out(&h.run(&["doctor"])), err(&h.run(&["doctor"]))).contains("cut short")
    );
}

#[test]
fn g55_unknown_pool_reason_is_visible() {
    let mut h = Harness::new("g55-reason");
    let telemetry = h.state.join("telemetry");
    std::fs::create_dir_all(&telemetry).unwrap();
    std::fs::copy(
        fixtures().join("quota/claude-tight-codex-ok.json"),
        telemetry.join("quota.json"),
    )
    .unwrap();
    h.set("HORCH_NOW", "2026-09-28T18:30:00Z");
    let why = "reading from 2026-09-28T17:55:00Z is stale";
    let o = h.run(&["quota"]);
    assert!(o.status.success(), "{}", err(&o));
    let text = out(&o);
    assert!(
        text.lines().any(|l| l == format!("claude: {why}")),
        "{text}"
    );
    let j = h.run(&["quota", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&out(&j)).unwrap();
    assert_eq!(value["pools"]["claude"]["state"], "unknown");
    assert_eq!(value["pools"]["claude"]["reason"], why);
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures()
            .join("quota/claude-unknown-codex-ok.json")
            .to_string_lossy(),
    );
    let text = out(&h.run(&["quota"]));
    let row = text.lines().find(|l| l.starts_with("claude")).unwrap();
    assert!(
        row.contains("UNKNOWN") && row.ends_with("probe timed out after 10s"),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l == "claude: probe timed out after 10s"),
        "{text}"
    );
}

fn fleet(name: &str, scenario: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set("HORCH_FAULT", "delivery-probe-ms:100");
    h.set("HORCH_NO_WAKE", "1").set("HORCH_NO_WATCHDOG", "1");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h.set("HORCH_WORKSPACE_ID", "w1")
        .set("HORCH_FAKE_SCENARIO", scenario);
    herdr(&h, &["workspace", "create", "--label", name]);
    h
}
fn herdr(h: &Harness, args: &[&str]) -> serde_json::Value {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    let o = cmd.args(args).output().unwrap();
    assert!(o.status.success(), "{}", err(&o));
    serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()["result"].clone()
}
fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "{} {}", out(&o), err(&o));
    out(&o)
}

fn queue_race_tasks(h: &Harness) {
    ok(
        h,
        &["ledger", "run", "new", "race", "--heartbeat-every", "1"],
    );
    for n in 1..=2 {
        let file = h.project.join(format!("race-{n}.md"));
        std::fs::write(&file, format!("# Race {n}\n**Check:** `true`\n")).unwrap();
        let file = file.to_string_lossy().into_owned();
        ok(
            h,
            &["ledger", "add", "--file", &file, "--primary", "codex-terra"],
        );
    }
}

fn spawn_2_workers_at_once(h: &Harness) {
    let argv = [
        "spawn",
        "codex-terra",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ];
    let mut first = argv.to_vec();
    first.extend(["--role", "codex-terra-1"]);
    let mut second = argv.to_vec();
    second.extend(["--role", "codex-terra-2"]);
    let a = h
        .horch(&first)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let b = h
        .horch(&second)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    for child in [a, b] {
        let o = child.wait_with_output().unwrap();
        assert!(o.status.success(), "{}", err(&o));
    }
}

fn stop_live_agents(h: &Harness) {
    let store = horch_core::taskledger::Store::open(&h.root.join("ledger.sqlite3")).unwrap();
    let mut query=store.conn().prepare("SELECT agent_pid,agent_started FROM workers WHERE status IN ('spawning','starting','claiming','working') AND agent_pid IS NOT NULL").unwrap();
    let pids = query
        .query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u64>(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    for (pid, started) in pids {
        horch_core::procid::signal_same(pid, started, 15);
    }
}

#[test]
fn g52_concurrent_workers_get_their_own_session_and_transcript() {
    let h = fleet("g52-race", "exec,stay");
    queue_race_tasks(&h);
    spawn_2_workers_at_once(&h);
    let workers = wait("two session transcripts", || {
        let state: serde_json::Value =
            serde_json::from_str(&out(&h.run(&["ledger", "status", "--json"]))).ok()?;
        let ws: Vec<_> = state["workers"]
            .as_array()?
            .iter()
            .map(|w| w["worker"].clone())
            .filter(|w| w["kind"] == "worker")
            .collect();
        (ws.len() == 2
            && ws
                .iter()
                .all(|w| w["session_id"].is_string() && w["transcript_path"].is_string()))
        .then_some(ws)
    });
    assert_ne!(workers[0]["session_id"], workers[1]["session_id"]);
    assert_ne!(workers[0]["transcript_path"], workers[1]["transcript_path"]);
    let records = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    )
    .read()
    .unwrap();
    for w in workers.iter().rev() {
        let record = records
            .iter()
            .find(|r| Some(r.record_id.as_str()) == w["legacy_record_id"].as_str())
            .unwrap();
        assert_eq!(record.session_id.as_deref(), w["session_id"].as_str());
        let transcript = std::fs::read_to_string(w["transcript_path"].as_str().unwrap()).unwrap();
        assert!(transcript.contains(&horch_core::harness::codex::launch_token(&record.record_id)));
    }
    for w in &workers {
        let pid = w["agent_pid"].as_u64().unwrap() as u32;
        let started = w["agent_started"].as_u64().unwrap();
        assert!(horch_core::procid::signal_same(pid, started, 15));
    }
    wait("old launches exited", || {
        let current = ledger_records(&h);
        workers
            .iter()
            .all(|w| {
                current.iter().any(|r| {
                    Some(r.record_id.as_str()) == w["legacy_record_id"].as_str()
                        && !r.execution_status().is_live()
                })
            })
            .then_some(())
    });
    for (index, w) in workers.iter().enumerate() {
        let record = w["legacy_record_id"].as_str().unwrap();
        let session = w["session_id"].as_str().unwrap();
        let role = format!("codex-terra-resume-{index}");
        ok(
            &h,
            &[
                "spawn",
                "--resume",
                record,
                "--role",
                &role,
                "--from-pane",
                "w1:p1",
                "--no-tile",
                "--force",
            ],
        );
        wait("resume uses own session", || {
            h.calls_of("codex")
                .iter()
                .any(|call| call["resumed"] == session)
                .then_some(())
        });
    }
    stop_live_agents(&h);
}

fn ledger_records(h: &Harness) -> Vec<horch_core::execution::legacy::Record> {
    ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    )
    .read()
    .unwrap()
}

#[test]
fn g54_doctor_missing_mcp_and_hanging_docker_are_warnings() {
    let h = fleet("g54-services", "");
    let roster = h.home.join(".config/horch/teammates");
    std::fs::create_dir_all(&roster).unwrap();
    std::fs::write(roster.join("service-test.md"),"---\nname: service-test\nbrief_description: Service check\ncategories: [general]\nagent: claude\nmodel: sonnet\ndisallowed_tools: [Agent]\nrequires: [docker]\nmcp_servers:\n  absent-service:\n    command: definitely-not-installed\n  remote-http:\n    type: http\n    url: https://example.invalid/mcp\n    command: remote-command-must-not-be-checked\n---\nservice worker\n").unwrap();
    h.write_bin(
        "docker",
        b"#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\nexec /bin/sleep 600\n",
    );
    let mut warm = std::process::Command::new(h.bin.join("docker"));
    h.seal(&mut warm);
    let warmed = horch_e2e::harness::warm(warm.arg("warm")).unwrap();
    assert!(warmed.status.success());
    let text = doctor_output(&h);
    assert!(text.contains("Docker daemon version timed out"), "{text}");
    assert!(
        text.contains("service-test: MCP server absent-service command definitely-not-installed"),
        "{text}"
    );
    assert_eq!(text.matches("MCP server absent-service").count(), 1);
    assert!(!text.contains("MCP server remote-http"), "{text}");
    let check = h.run(&["teammates", "--check"]);
    assert!(check.status.success(), "{}{}", out(&check), err(&check));
}

fn doctor_output(h: &Harness) -> String {
    use std::sync::{Arc, Mutex};
    let mut child = h
        .horch(&["doctor"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = Arc::new(Mutex::new(String::new()));
    let readers = [
        read_into(
            child.stdout.take().unwrap(),
            Arc::new(Mutex::new(String::new())),
        ),
        read_into(child.stderr.take().unwrap(), Arc::clone(&stderr)),
    ];
    let status = horch_e2e::harness::wait_for_or(
        "horch doctor to exit",
        || child.try_wait().unwrap(),
        || format!("doctor stderr so far:\n{}", stderr.lock().unwrap()),
    );
    let [stdout, stderr] = readers.map(|r| r.join().unwrap());
    let text = format!("{stdout}{stderr}");
    assert!(status.success(), "{text}");
    text
}

fn read_into(
    from: impl std::io::Read + Send + 'static,
    into: std::sync::Arc<std::sync::Mutex<String>>,
) -> std::thread::JoinHandle<String> {
    use std::io::BufRead;
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(from).lines().map_while(Result::ok) {
            let mut text = into.lock().unwrap();
            text.push_str(&line);
            text.push('\n');
        }
        let text = into.lock().unwrap().clone();
        text
    })
}

fn handoff_note(h: &Harness) -> String {
    format!(
        "handoff: {}",
        h.state.join("handoffs/w1/sonnet-1-whats-next.md").display()
    )
}

fn compact_world(name: &str, over: bool) -> (Harness, String) {
    let mut h = fleet(name, "");
    let sid = if over {
        "11111111-1111-4111-8111-111111111111"
    } else {
        "33333333-3333-4333-8333-333333333333"
    };
    let source =
        horch_e2e::harness::repo_root().join("crates/horch-core/tests/fixtures/context/home");
    h.copy_in(&source, &h.home);
    let pane = herdr(&h, &["pane", "split", "w1:p1", "--direction", "right"])["pane"]["pane_id"]
        .as_str()
        .unwrap()
        .to_string();
    herdr(
        &h,
        &[
            "pane",
            "test-state",
            &pane,
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    herdr(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    let mailbox = horch_core::messaging::mailbox::Mailbox::under(&h.state, "w1");
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    std::fs::write(mailbox.dir().join("sonnet-1.id"), &pane).unwrap();
    std::fs::write(mailbox.dir().join("orchestrator.id"), "w1:p1").unwrap();
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    ledger
        .start(horch_core::execution::legacy::Record {
            record_id: "r-compact".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some(sid.into()),
            task: "work".into(),
            ..Default::default()
        })
        .unwrap();
    ledger
        .update(|rows| {
            let r = rows
                .iter_mut()
                .find(|r| r.record_id == "r-compact")
                .unwrap();
            r.workspace_id = Some("w1".into());
            r.pane_id = Some(pane.clone());
            Ok(())
        })
        .unwrap();
    h.set("HORCH_RECORD_ID", "r-compact")
        .set("HORCH_ROLE", "sonnet-1");
    (h, pane)
}

#[test]
fn g53_progress_warns_once_and_missing_handoff_is_refused() {
    let (h, _) = compact_world("g53-missing", true);
    let a = h.run(&["note", "starting"]);
    assert!(a.status.success(), "{}", err(&a));
    assert!(out(&a).contains("Context warning"), "{}", out(&a));
    let b = h.run(&["note", &handoff_note(&h)]);
    assert!(b.status.success());
    assert!(
        err(&b).contains("handoff") && err(&b).contains("missing"),
        "{}{}",
        out(&b),
        err(&b)
    );
    assert!(!out(&b).contains("Context warning"));
    assert!(!h
        .calls_of("herdr")
        .iter()
        .any(|c| c["argv"].to_string().contains("/compact")));
}

#[test]
fn g53_below_threshold_handoff_does_not_schedule() {
    let (h, _) = compact_world("g53-small", false);
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    ledger
        .append("r-compact", "context-warned", "earlier warning")
        .unwrap();
    let o = h.run(&["note", &handoff_note(&h)]);
    assert!(o.status.success());
    assert!(!out(&o).contains("scheduled"));
    assert!(!err(&o).contains("missing"));
}

#[test]
fn g50_live_foreign_runs_and_legacy_orchestrators_warn_but_do_not_block() {
    let h = fleet("g50-runs", "");
    herdr(&h, &["workspace", "create", "--label", "other"]);
    let mut new = h.horch(&["ledger", "run", "new", "foreign"]);
    new.env("HORCH_WORKSPACE_ID", "w2");
    let o = new.output().unwrap();
    assert!(o.status.success(), "{}", err(&o));
    let o = h.run(&[
        "spawn",
        "sonnet",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        err(&o).contains("NOTE: live orchestrator in workspace w2 (run foreign)"),
        "{}",
        err(&o)
    );
    let o = h.run(&["fleet", "opus", "--no-update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        out(&o).contains(&format!("horch {}", env!("CARGO_PKG_VERSION"))),
        "{}",
        out(&o)
    );
    assert!(
        err(&o).contains("WARNING: live orchestrator in workspace w2 (run foreign)"),
        "{}",
        err(&o)
    );
    herdr(&h, &["workspace", "close", "w2"]);
    let o = h.run(&[
        "spawn",
        "sonnet",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(!err(&o).contains("w2 (run foreign)"), "{}", err(&o));
}

#[test]
fn g50_legacy_orchestrator_and_host_load_are_advisory() {
    let mut h = fleet("g50-legacy", "");
    herdr(&h, &["workspace", "create", "--label", "legacy"]);
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    ledger
        .start(horch_core::execution::legacy::Record {
            record_id: "orchestrator-old".into(),
            kind: "orchestrator".into(),
            role: "orchestrator".into(),
            workspace_id: Some("w2".into()),
            ..Default::default()
        })
        .unwrap();
    let machine = h.root.join("machine.json");
    std::fs::write(&machine,json!({"os":"linux","arch":"x86_64","cpus":2,"load_average_1m":3.5,"mem_total_bytes":null,"mem_available_bytes":null,"disk_free_bytes":null,"disk_total_bytes":null,"gpu":"unknown","max_open_files":null,"max_processes":null}).to_string()).unwrap();
    h.set("HORCH_MACHINE_FILE", machine.to_string_lossy());
    let argv = [
        "spawn",
        "sonnet",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ];
    let o = h.run(&argv);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        err(&o).contains("NOTE: live orchestrator in workspace w2"),
        "{}",
        err(&o)
    );
    assert!(
        err(&o).contains("load 3.50 is at or above 2 CPUs"),
        "{}",
        err(&o)
    );
    let mut below: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&machine).unwrap()).unwrap();
    below["load_average_1m"] = json!(1.0);
    std::fs::write(&machine, below.to_string()).unwrap();
    h.set("HORCH_WORKSPACE_ID", "w2");
    let o = h.run(&[
        "spawn",
        "sonnet",
        "--from-pane",
        "w2:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(!err(&o).contains("live orchestrator"), "{}", err(&o));
    assert!(!err(&o).contains("1-minute load"), "{}", err(&o));
}

#[test]
fn g53_ledger_handoff_compacts_resumes_and_records_progress_once() {
    let (mut h, pane) = compact_world("g53-auto", true);
    let (worker, db) = compacting_ledger_worker(&mut h);
    let warning = ok(&h, &["ledger", "progress", "starting work"]);
    assert!(warning.contains("Context warning"), "{warning}");
    assert!(!ok(&h, &["ledger", "progress", "still working"]).contains("Context warning"));
    fake_compact_transcript(&mut h);
    let handoff = h.state.join("handoffs/w1/sonnet-1-whats-next.md");
    std::fs::create_dir_all(handoff.parent().unwrap()).unwrap();
    std::fs::write(&handoff, "# Handoff\ncontinue\n").unwrap();
    pane_state(&h, &pane, "working");
    let scheduled = ok(&h, &["ledger", "progress", &handoff_note(&h)]);
    assert!(scheduled.contains("scheduled"), "{scheduled}");
    let (job, started) = compaction_job(&h);
    let again = ok(&h, &["compact", "sonnet-1"]);
    assert!(again.contains("already running"), "{again}");
    pane_state(&h, &pane, "idle");
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    wait("completed compaction", || {
        ledger
            .get("r-compact")
            .ok()?
            .history
            .iter()
            .any(|e| e.event == "compacted")
            .then_some(())
    });
    assert_one_compaction_resumes_from(&h, &handoff);
    let (source, text): (String, String) = wait("task-ledger compaction progress", || {
        db.conn().query_row("SELECT w.last_progress_source,e.text FROM workers w JOIN events e ON e.worker_id=w.worker_id WHERE w.worker_id=?1 AND e.text LIKE 'compaction completed:%'",[&worker],|r|Ok((r.get(0)?,r.get(1)?))).ok()
    });
    assert_eq!(source, "transcript");
    assert!(text.contains("1201"));
    wait("the compaction job to exit", || {
        (!horch_core::procid::alive(job, Some(started))).then_some(())
    });
}

fn compaction_job(h: &Harness) -> (u32, u64) {
    let spawned = jobfile::job_dir(&h.state, "w1", "sonnet-1").join(jobfile::SPAWNED_FILE);
    let spawned: jobfile::Spawned =
        serde_json::from_slice(&std::fs::read(spawned).unwrap()).unwrap();
    let started = horch_core::procid::start_time(spawned.pid).expect("the job runs");
    (spawned.pid, started)
}

fn compacting_ledger_worker(h: &mut Harness) -> (String, horch_core::taskledger::Store) {
    ok(h, &["ledger", "run", "new", "compact"]);
    let worker = ok(h, &["ledger", "worker", "new", "--persona", "sonnet"])
        .trim()
        .to_string();
    h.set("HORCH_WORKER_ID", &worker);
    let db = horch_core::taskledger::Store::open(&h.root.join("ledger.sqlite3")).unwrap();
    db.conn()
        .execute(
            "UPDATE workers SET legacy_record_id='r-compact', status='working' WHERE worker_id=?1",
            [&worker],
        )
        .unwrap();
    (worker, db)
}

fn fake_compact_transcript(h: &mut Harness) {
    let transcript = horch_core::usage::Locations::from_context(
        &horch_core::runtime::RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new(&h.project).with("HOME", &h.home.to_string_lossy()),
        )
        .unwrap(),
    );
    let transcript = horch_core::telemetry::context::read_current(
        &transcript,
        &h.state.join("context"),
        "claude",
        Some("11111111-1111-4111-8111-111111111111"),
    )
    .unwrap()
    .transcript;
    h.set(
        "HORCH_FAKE_COMPACT_TRANSCRIPT",
        transcript.to_string_lossy(),
    );
}

fn pane_state(h: &Harness, pane: &str, status: &str) {
    herdr(
        h,
        &[
            "pane",
            "test-state",
            pane,
            "--status",
            status,
            "--agent",
            "claude",
        ],
    );
}

fn assert_one_compaction_resumes_from(h: &Harness, handoff: &std::path::Path) {
    let calls = h.calls_of("herdr");
    let lines: Vec<_> = calls
        .iter()
        .filter_map(|c| c["argv"].as_array())
        .filter(|a| {
            a.first().and_then(|x| x.as_str()) == Some("agent")
                && a.get(1).and_then(|x| x.as_str()) == Some("prompt")
        })
        .filter_map(|a| a.get(3).and_then(|x| x.as_str()))
        .collect();
    assert_eq!(
        lines.iter().filter(|l| l.starts_with("/compact")).count(),
        1,
        "{lines:?}"
    );
    let resume = format!("Read {} now. Then continue", handoff.display());
    assert!(lines.iter().any(|l| l.contains(&resume)), "{lines:?}");
    assert!(!h.project.join("ai_docs/handoffs").exists());
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("Command card:") || l.contains("decisions.md")),
        "{lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("compaction started for sonnet-1"))
            .count(),
        1,
        "{lines:?}"
    );
}

#[test]
fn g49_spawn_doctor_and_inbox_warn_once_and_name_installed_binary() {
    let h = fleet("g49-path", "");
    h.write_warmed("horch", b"#!/bin/sh\nexit 0\n");
    std::fs::write(h.state.join("self-check.json"),json!({"checked_at":"2020-01-01T00:00:00Z","latest_tag":"v99.0.0","html_url":"https://example.invalid"}).to_string()).unwrap();
    for argv in [
        &[
            "spawn",
            "sonnet",
            "--from-pane",
            "w1:p1",
            "--no-tile",
            "--force",
        ][..],
        &["doctor"],
        &["inbox"],
    ] {
        let o = h.run(argv);
        assert!(o.status.success(), "{}{}", out(&o), err(&o));
        assert_eq!(err(&o).matches("stale horch").count(), 1, "{}", err(&o));
        assert!(
            err(&o).contains(&h.bin.join("horch").to_string_lossy().to_string()),
            "{}",
            err(&o)
        );
        assert!(
            err(&o).contains(&Harness::horch_bin().to_string_lossy().to_string()),
            "{}",
            err(&o)
        );
    }
}

#[test]
fn g51_pane_gone_context_filters_and_completed_summaries() {
    let mut h = fleet("g51-context", "");
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    for (id, role, ws) in [
        ("a", "sonnet-1", "w1"),
        ("b", "sonnet-2", "w2"),
        ("same-role-other-fleet", "sonnet-1", "w2"),
        ("done", "sonnet-3", "w1"),
    ] {
        ledger
            .start(horch_core::execution::legacy::Record {
                record_id: id.into(),
                role: role.into(),
                agent: "claude".into(),
                tier: "sonnet".into(),
                model: "sonnet".into(),
                workspace_id: Some(ws.into()),
                pane_id: Some("absent-pane".into()),
                ..Default::default()
            })
            .unwrap();
    }
    ledger.finish("done", "one\ntwo\nthree").unwrap();
    let o = h.run(&["sessions", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["pane_gone"], true);
    let o = h.run(&["sessions", "--live", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert!(out(&h.run(&["sessions"])).contains("(pane gone)"));
    let text = out(&h.run(&["sessions"]));
    assert!(
        text.lines()
            .any(|l| l.starts_with("  ") && l.ends_with("two")),
        "{text}"
    );
    for (argv, count) in [
        (&["context", "--json"][..], 1),
        (&["context", "--all-workspaces", "--json"][..], 3),
        (
            &[
                "context",
                "--all-workspaces",
                "--role",
                "sonnet-2",
                "--live",
                "--json",
            ][..],
            1,
        ),
    ] {
        let o = h.run(argv);
        assert!(o.status.success(), "{}", err(&o));
        let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), count, "{}", out(&o));
    }
    h.unset("HORCH_WORKSPACE_ID");
    let o = h.run(&["sessions", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 4);
}

#[test]
fn g55_unparseable_probe_reports_parser_error_in_quota() {
    let mut h = Harness::new("g55-unparse");
    h.set("HORCH_FAKE_SCENARIO", "error");
    h.set(
        "HORCH_PROBE_TIMEOUT_MS",
        horch_e2e::harness::DEADLINE.as_millis().to_string(),
    );
    for name in ["claude", "codex", "agy"] {
        let mut cmd = std::process::Command::new(h.bin.join(name));
        h.seal(&mut cmd);
        assert!(cmd.arg("--version").output().unwrap().status.success());
    }
    let o = h.run(&["quota", "--refresh", "--json"]);
    assert!(o.status.success(), "{}", err(&o));
    let value: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(value["pools"]["claude"]["state"], "unknown");
    let reason = value["pools"]["claude"]["reason"].as_str().unwrap();
    assert!(
        reason.contains("rate_limits") || reason.contains("windows"),
        "{reason}"
    );
    assert!(out(&h.run(&["quota"])).contains(reason));
}

#[cfg(target_os = "linux")]
#[test]
fn g54_sandbox_warning_matches_launch_on_unsupported_host() {
    let mut h = fleet("g54-sandbox", "");
    h.remove_linux_sandbox();
    let roster = h.root.join("roster");
    std::fs::create_dir_all(&roster).unwrap();
    std::fs::write(roster.join("sandbox-test.md"),"---\nname: sandbox-test\nbrief_description: Sandboxed worker\nagent: claude\nmodel: sonnet\nsandbox:\n  enabled: true\n---\nworker\n").unwrap();
    h.set("HORCH_TEAMMATES_DIR", roster.to_string_lossy());
    let o = h.run(&["doctor"]);
    assert!(o.status.success());
    assert!(
        err(&o).contains(
            "sandbox-test: refusing to launch without a sandbox: bwrap and socat not on PATH"
        ),
        "{}",
        err(&o)
    );

    let launch = launch_worker(&h, "sandbox-test");

    assert!(!launch.status.success(), "{}", err(&launch));
    assert!(
        err(&launch).contains("refusing to launch without a sandbox: bwrap and socat not on PATH"),
        "{}",
        err(&launch)
    );
}

#[cfg(target_os = "linux")]
fn launch_worker(h: &Harness, teammate: &str) -> std::process::Output {
    let spawn = [
        "spawn",
        teammate,
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ];
    let pane = ok(h, &spawn);
    let mut worker = h.spawned_worker(&format!("{teammate}-1"));
    worker.env("HERDR_PANE_ID", pane.lines().last().unwrap().trim());
    worker.output().unwrap()
}

#[test]
fn g52_done_discovery_uses_the_same_launch_token() {
    let mut h = fleet("g52-done", "");
    let role = "codex-terra-1";
    let pane = ok(
        &h,
        &[
            "spawn",
            "codex-terra",
            "--role",
            role,
            "--from-pane",
            "w1:p1",
            "--no-tile",
            "--force",
        ],
    )
    .trim()
    .to_string();
    let ledger = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    );
    let record = ledger
        .read()
        .unwrap()
        .into_iter()
        .find(|r| r.role == role)
        .unwrap();
    let mailbox = horch_core::messaging::mailbox::Mailbox::under(&h.state, "w1");
    std::fs::write(mailbox.dir().join(format!(".{role}.launch-marker")), "").unwrap();
    let sessions = h.home.join(".codex/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    for (sid, rid) in [
        (
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            record.record_id.as_str(),
        ),
        ("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb", "another-launch"),
    ] {
        std::fs::write(sessions.join(format!("rollout-stamp-{sid}.jsonl")),format!("{}\n{}\n",json!({"type":"session_meta","payload":{"cwd":h.project}}),json!({"type":"event_msg","payload":{"type":"user_message","message":horch_core::harness::codex::launch_token(rid)}}))).unwrap();
    }
    h.set("HORCH_RECORD_ID", &record.record_id)
        .set("HORCH_ROLE", role)
        .set("HERDR_PANE_ID", pane.clone());
    ok(&h, &["done", "finished"]);
    assert_eq!(
        ledger.get(&record.record_id).unwrap().session_id.as_deref(),
        Some("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa")
    );
    wait("the close-pane job to exit", || {
        (!close_job_runs(&h, &pane)).then_some(())
    });
}

fn close_job_runs(h: &Harness, pane: &str) -> bool {
    let command = format!("horch close-pane {pane}");
    let root = h.root.to_string_lossy();
    let environments = commands_with_environment();
    processes()
        .iter()
        .filter(|p| p.command.ends_with(&command))
        .any(|p| environments.get(&p.pid).is_none_or(|e| e.contains(&*root)))
}

#[test]
fn g53_first_handoff_without_prior_warning_does_not_schedule() {
    let (h, _) = compact_world("g53-no-ask", true);
    let o = h.run(&["note", &handoff_note(&h)]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("Context warning"));
    assert!(!out(&o).contains("scheduled"));
    assert!(!err(&o).contains("missing"));
    assert!(!h
        .calls_of("herdr")
        .iter()
        .any(|c| c["argv"].to_string().contains("/compact")));
}
