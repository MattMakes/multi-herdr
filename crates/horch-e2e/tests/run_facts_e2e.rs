#![cfg(unix)]

use std::path::PathBuf;
use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::{json, Value};

const PINNED: &str = "2026-09-28T18:00:00Z";
const ANSWERED_AT: &str = "2026-09-28T18:07:30Z";
const GATE_QUESTION: &str = "Approve the design before phase 2?";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn json_of(h: &Harness, args: &[&str]) -> Value {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)))
}

fn quota_path(h: &Harness) -> PathBuf {
    h.root.join("quota.json")
}

fn machine_path(h: &Harness) -> PathBuf {
    h.root.join("machine.json")
}

fn write_quota(h: &Harness, edit: impl FnOnce(&mut Value)) {
    let mut quota: Value =
        serde_json::from_slice(&std::fs::read(fixtures().join("quota/all-ok.json")).unwrap())
            .unwrap();
    edit(&mut quota);
    std::fs::write(quota_path(h), quota.to_string()).unwrap();
}

fn write_machine(h: &Harness, cpus: u32, load: f64) {
    let machine = json!({
        "os": "linux", "arch": "x86_64", "cpus": cpus, "load_average_1m": load,
        "mem_total_bytes": null, "mem_available_bytes": null, "disk_free_bytes": null,
        "disk_total_bytes": null, "gpu": "unknown", "max_open_files": null,
        "max_processes": null
    });
    std::fs::write(machine_path(h), machine.to_string()).unwrap();
}

fn fleet(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "stay");
    h.set("HORCH_NOW", PINNED);
    write_quota(&h, |_| {});
    write_machine(&h, 8, 0.5);
    h.set("HORCH_QUOTA_FILE", quota_path(&h).to_string_lossy());
    h.set("HORCH_MACHINE_FILE", machine_path(&h).to_string_lossy());
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    std::fs::create_dir_all(h.state.join("herdr-orchestration-w1")).unwrap();
    ok(&h, &["ledger", "run", "new", "alpha"]);
    h
}

fn ticket(h: &Harness, name: &str) -> String {
    let dir = h.project.join("tickets");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.md"));
    std::fs::write(&path, format!("# {name}\n")).unwrap();
    path.to_string_lossy().into_owned()
}

fn queue(h: &Harness, name: &str, persona: &str) {
    let path = ticket(h, name);
    ok(h, &["ledger", "add", "--file", &path, "--primary", persona]);
}

fn watch(h: &Harness) {
    let o = h.run(&["ledger", "watch", "--once"]);
    assert!(o.status.success(), "{}", text(&o));
}

fn events(h: &Harness, kind: &str) -> Vec<String> {
    json_of(h, &["ledger", "events", "--json"])
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == kind)
        .map(|e| e["text"].as_str().unwrap().to_string())
        .collect()
}

fn facts(h: &Harness) -> Value {
    json_of(h, &["ledger", "facts", "--records", "--json"])
}

fn status_json(h: &Harness) -> Value {
    let o = h.run(&["ledger", "status", "--json"]);
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)))
}

fn spawned_workers(h: &Harness) -> Vec<Value> {
    status_json(h)["workers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["worker"].clone())
        .filter(|w| w["kind"] == "worker" && w["ended_at"].is_null())
        .collect()
}

fn refused_launches(h: &Harness) -> Vec<Value> {
    status_json(h)["workers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["worker"].clone())
        .filter(|w| w["kind"] == "worker" && w["status"] == "launch_failed")
        .collect()
}

fn wait_spans(facts: &Value, task: usize) -> Vec<Value> {
    facts["tasks"][task]["wait_spans"]["spans"]
        .as_array()
        .unwrap()
        .clone()
}

fn open_span(facts: &Value, task: usize) -> Value {
    let open: Vec<Value> = wait_spans(facts, task)
        .into_iter()
        .filter(|s| s["ended_at"].is_null())
        .collect();
    assert_eq!(open.len(), 1, "{facts:#}");
    open[0].clone()
}

fn task_status(h: &Harness, task: &str) -> Value {
    json_of(h, &["ledger", "show", task, "--json"])["task"]["status"].clone()
}

fn release_a_hold(h: &Harness) {
    ok(h, &["ledger", "hold", "T-1", "one moment"]);
    ok(h, &["ledger", "requeue", "T-1", "go"]);
}

fn can_start_wakes(h: &Harness) -> Vec<String> {
    events(h, "woke")
        .into_iter()
        .filter(|w| w.contains("Tasks can start"))
        .collect()
}

fn assert_refused(h: &Harness, sub_reason: &str, cause: &str) {
    watch(h);
    assert_eq!(spawned_workers(h), Vec::<Value>::new());
    assert_eq!(task_status(h, "T-1"), "queued");
    let span = open_span(&facts(h), 0);
    assert_eq!(span["reason"], "spawn_refused", "{span}");
    assert_eq!(span["sub_reason"], sub_reason, "{span}");
    let cause_ref = span["cause_ref"].as_str().unwrap();
    assert!(cause_ref.contains(cause), "{cause_ref:?} lacks {cause:?}");
    let refused = events(h, "auto_spawn_refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].starts_with("T-1 gets no opus worker:") && refused[0].contains(sub_reason),
        "{refused:?}"
    );
    assert_eq!(events(h, "auto_spawned"), Vec::<String>::new());
}

fn assert_spawned_after_release(h: &Harness, refused: &str) {
    watch(h);
    let workers = spawned_workers(h);
    assert_eq!(workers.len(), 1, "{workers:#?}");
    let task_id = facts(h)["tasks"][0]["task_id"].clone();
    assert_eq!(workers[0]["target_task_id"], task_id);
    assert_eq!(workers[0]["persona"], "opus");
    let started = events(h, "auto_spawned");
    assert_eq!(started.len(), 1, "{started:?}");
    let facts = facts(h);
    let closed: Vec<Value> = wait_spans(&facts, 0)
        .into_iter()
        .filter(|s| s["sub_reason"] == refused)
        .collect();
    assert!(!closed.is_empty(), "{facts:#}");
    assert!(
        closed.iter().all(|s| s["ended_at"].is_string()),
        "{closed:?}"
    );
    assert_eq!(open_span(&facts, 0)["reason"], "worker_on_its_way");
}

#[test]
fn a_startable_task_gets_a_worker_from_the_watchdog_with_no_orchestrator_turn() {
    let h = fleet("rf-auto-spawn");
    queue(&h, "01-a", "opus");
    assert_eq!(spawned_workers(&h), Vec::<Value>::new());
    release_a_hold(&h);
    assert_eq!(can_start_wakes(&h), Vec::<String>::new());
    watch(&h);
    let workers = spawned_workers(&h);
    assert_eq!(workers.len(), 1, "{workers:#?}");
    let facts = facts(&h);
    let task_id = facts["tasks"][0]["task_id"].clone();
    assert_eq!(workers[0]["target_task_id"], task_id);
    assert_eq!(workers[0]["persona"], "opus");
    assert!(workers[0]["pane_id"].is_string(), "{:#?}", workers[0]);
    let spawns = &facts["auto_spawns"]["rows"];
    assert_eq!(spawns.as_array().unwrap().len(), 1, "{spawns}");
    assert_eq!(spawns[0]["kind"], "auto_spawned");
    assert_eq!(spawns[0]["actor"], "horch");
    assert_eq!(spawns[0]["task_id"], task_id);
    assert_eq!(spawns[0]["worker_id"], workers[0]["worker_id"]);
    assert!(spawns[0]["text"].as_str().unwrap().ends_with("for T-1."));
    assert_eq!(can_start_wakes(&h), Vec::<String>::new());
    watch(&h);
    assert_eq!(spawned_workers(&h).len(), 1);
    assert_eq!(events(&h, "auto_spawned").len(), 1);
}

#[test]
fn an_operator_hold_and_a_ready_workflow_gate_get_no_worker_and_the_gate_still_asks() {
    let h = fleet("rf-hold-gate");
    let held = ticket(&h, "01-held");
    ok(&h, &["ledger", "add", "--file", &held, "--primary", "opus"]);
    ok(&h, &["ledger", "hold", "T-1", "operator review"]);
    let dir = h.project.join("gated");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("02-gated.md"),
        "# 02: Gated\n\n**Persona:** primary `opus` · **Parallel:** no\n**Check:** `true`\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("MAP.md"),
        format!(
            "# Map: gated\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n\
             | [02](02-gated.md) | Gated | - | 1 | operator: {GATE_QUESTION} |\n"
        ),
    )
    .unwrap();
    ok(&h, &["ledger", "add-map", "gated/MAP.md"]);
    let held_by = |task: &str| {
        json_of(&h, &["ledger", "show", task, "--json"])["task"]["held_reason"].clone()
    };
    assert_eq!(held_by("T-1"), "operator: operator review");
    assert_eq!(held_by("T-2"), format!("gate: {GATE_QUESTION}"));
    watch(&h);
    assert_eq!(spawned_workers(&h), Vec::<Value>::new());
    assert_eq!(events(&h, "auto_spawned"), Vec::<String>::new());
    assert_eq!(events(&h, "auto_spawn_refused"), Vec::<String>::new());
    let gate: Vec<String> = events(&h, "woke")
        .into_iter()
        .filter(|w| w.contains("QUESTION:") && w.contains("operator gate"))
        .collect();
    assert_eq!(gate.len(), 1, "{gate:?}");
    assert!(gate[0].contains(GATE_QUESTION), "{gate:?}");
}

#[test]
fn a_pool_pace_hold_leaves_the_task_queued_and_records_the_refusal() {
    let h = fleet("rf-pool-pace");
    write_quota(&h, |q| {
        q["pools"]["claude"]["windows"][1]["used"] = json!(0.8);
        q["pools"]["codex"]["windows"][0]["used"] = json!(0.7);
    });
    queue(&h, "01-a", "opus");
    assert_refused(&h, "pool_pace", "claude at limit 1.5x: pace 1.8x");
    write_quota(&h, |_| {});
    assert_spawned_after_release(&h, "pool_pace");
}

#[test]
fn an_exhausted_pool_leaves_the_task_queued_until_the_pool_resets() {
    let mut h = fleet("rf-usage-limit");
    write_quota(&h, |q| {
        for (pool, window) in [("claude", 1), ("codex", 0)] {
            q["pools"][pool]["windows"][window]["used"] = json!(0.99);
            q["pools"][pool]["windows"][window]["resets_at"] = json!("2026-09-28T18:00:20Z");
        }
    });
    queue(&h, "01-a", "opus");
    assert_refused(&h, "usage_limit", "claude");
    let launches = refused_launches(&h);
    assert_eq!(launches.len(), 1, "{launches:#?}");
    let reason = launches[0]["end_reason"].as_str().unwrap();
    assert!(
        reason.starts_with("REFUSED: opus cannot start."),
        "{reason}"
    );
    h.set("HORCH_NOW", "2026-09-28T18:00:19Z");
    assert_refused(&h, "usage_limit", "claude");
    assert_eq!(refused_launches(&h), launches, "no new try");
    h.set("HORCH_NOW", "2026-09-28T18:00:20Z");
    assert_spawned_after_release(&h, "usage_limit");
    assert_eq!(refused_launches(&h), launches);
}

#[test]
fn a_host_load_hold_leaves_the_task_queued_and_records_the_load_limit() {
    let h = fleet("rf-load-limit");
    write_machine(&h, 2, 3.5);
    queue(&h, "01-a", "opus");
    assert_refused(&h, "load_limit", "2 CPUs at limit 2.00: load 3.50");
    write_machine(&h, 8, 0.5);
    assert_spawned_after_release(&h, "load_limit");
}

#[test]
fn a_paused_run_spawns_nothing_until_it_is_resumed() {
    let h = fleet("rf-pause-resume");
    ok(
        &h,
        &["ledger", "auto-spawn", "pause", "--reason", "replanning"],
    );
    queue(&h, "01-a", "opus");
    release_a_hold(&h);
    assert_refused(&h, "auto_spawn_paused", "replanning");
    let status = json_of(&h, &["ledger", "auto-spawn", "status", "--json"]);
    assert_eq!(status["paused"], true, "{status}");
    assert_eq!(status["reason"], "replanning", "{status}");
    let asked = can_start_wakes(&h);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains("Spawn: opus x1"), "{asked:?}");
    ok(&h, &["ledger", "auto-spawn", "resume"]);
    assert_spawned_after_release(&h, "auto_spawn_paused");
    let status = json_of(&h, &["ledger", "auto-spawn", "status", "--json"]);
    assert_eq!(status["paused"], false, "{status}");
}

fn claimed_worker(h: &Harness) -> (String, String) {
    watch(h);
    let workers = spawned_workers(h);
    assert_eq!(workers.len(), 1, "{workers:#?}");
    let worker = workers[0]["worker_id"].as_str().unwrap().to_string();
    let role = workers[0]["role"].as_str().unwrap().to_string();
    let pane = workers[0]["pane_id"].as_str().unwrap();
    std::fs::write(
        h.state
            .join("herdr-orchestration-w1")
            .join(format!("{role}.id")),
        pane,
    )
    .unwrap();
    let mut claim = h.horch(&["ledger", "claim"]);
    claim.env("HORCH_WORKER_ID", &worker);
    let o = claim.output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("Claimed T-1"));
    (worker, role)
}

fn tell_at(h: &Harness, at: &str, role: Option<&str>, args: &[&str]) {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_NOW", at);
    if let Some(role) = role {
        cmd.env("HORCH_ROLE", role);
    }
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
}

fn facts_at(h: &Harness, at: &str) -> Vec<u8> {
    let mut cmd = h.horch(&["ledger", "facts", "--records", "--json"]);
    cmd.env("HORCH_NOW", at);
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    o.stdout
}

#[test]
fn a_question_and_its_answer_come_back_paired_with_the_exact_wait_in_the_facts() {
    let h = fleet("rf-trail");
    queue(&h, "01-a", "opus");
    let (worker, role) = claimed_worker(&h);
    tell_at(
        &h,
        PINNED,
        Some(&role),
        &["tell", "orchestrator", "QUESTION: which option?"],
    );
    let asked: Value = serde_json::from_slice(&facts_at(&h, PINNED)).unwrap();
    let open = &asked["tasks"][0]["questions"]["rows"][0];
    assert_eq!(open["open"], true, "{open}");
    assert_eq!(open["wait_s"], Value::Null, "{open}");
    let id = open["mail_id"].as_str().unwrap().to_string();
    tell_at(
        &h,
        ANSWERED_AT,
        None,
        &["tell", &role, "--answers", &id, "Use option A"],
    );

    let first = facts_at(&h, ANSWERED_AT);
    assert_eq!(
        first,
        facts_at(&h, ANSWERED_AT),
        "the output is not deterministic"
    );
    let facts: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(facts["generated_at"], ANSWERED_AT);
    assert_answered_after_450_s(&facts["tasks"][0]["questions"]["rows"][0], &id, &role);
    assert_message_pair(&facts["tasks"][0]["messages"]["rows"], &id, &worker);
}

fn assert_answered_after_450_s(question: &Value, id: &str, role: &str) {
    assert_eq!(question["mail_id"], id, "{question}");
    assert_eq!(question["kind"], "question");
    assert_eq!(question["from_role"], role);
    assert_eq!(question["asked_at"], PINNED);
    assert_eq!(question["answered_at"], ANSWERED_AT);
    assert_eq!(question["wait_s"], 450);
    assert_eq!(question["open"], false);
}

fn assert_message_pair(messages: &Value, id: &str, worker: &str) {
    let rows = messages.as_array().unwrap();
    let pair: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|m| {
            (
                m["kind"].as_str().unwrap(),
                m["text"].as_str().unwrap(),
                m["worker_id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        pair,
        [
            ("question", "QUESTION: which option?", worker),
            ("answered", "Use option A", worker),
        ]
    );
    assert!(rows.iter().all(|m| m["mail_id"] == id));
}
