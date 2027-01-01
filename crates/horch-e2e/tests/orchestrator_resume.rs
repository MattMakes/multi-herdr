#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use horch_core::procid;
use horch_core::runtime::Backend;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::{runs, tasks, workers, Store};
use horch_e2e::harness::{fixtures, Harness};
use serde_json::{json, Value};

const PANE: &str = "w1:p1";
const CLEARED: &str = "cleared-sid-2";

#[test]
fn fleet_start_records_orchestrator_session_in_workers_and_clear_hook_updates_it() {
    let h = harness("resume-clear");
    successful(fleet(&h, &[]));
    run_pane_launch(&h);
    let store = ledger(&h);
    let worker = workers::find_live_orchestrator_in_workspace(store.conn(), "w1")
        .unwrap()
        .expect("the orchestrator registered in the task ledger");
    assert_eq!(worker.kind, "orchestrator");
    let original = worker.session_id.expect("fleet recorded a session ID");
    assert!(!original.is_empty());
    assert_ne!(original, CLEARED);

    let transcript = write_transcript(&h, CLEARED);
    clear_session(&h, &worker.worker_id, &transcript);

    let updated = workers::get(store.conn(), &worker.worker_id).unwrap();
    assert_eq!(updated.session_id.as_deref(), Some(CLEARED));
    assert_eq!(updated.transcript_path.as_deref(), transcript.to_str());
    let sessions = successful(h.run(&["sessions", "--json"]));
    let rows: Vec<Value> = serde_json::from_str(&sessions).unwrap();
    assert!(rows.iter().any(is_cleared_session), "{sessions}");
    let listed = successful(fleet(&h, &["--resume"]));
    assert!(listed.contains(CLEARED), "{listed}");
    assert!(!listed.contains(&original), "{listed}");

    successful(fleet(&h, &["--resume", CLEARED]));
    run_pane_launch(&h);
    let calls = calls(&h, "claude");
    assert!(
        calls.iter().any(|args| resumed_cleared_session(args)),
        "{calls:?}"
    );
}

#[test]
fn resume_by_id_on_running_session_focuses_pane_without_spawning_second_copy() {
    let h = harness("resume-running");
    let store = ledger(&h);
    let child = sleeper(&h);
    let pid = child.0.id();
    let started = procid::start_time(pid).expect("live child has a start time");
    let id = seed_session(&store, &h.project, "live-session", Some(PANE), None);
    workers::agent_started(store.conn(), &id, pid, Some(started)).unwrap();
    pane_with_session(&h, "w1", "live-session");

    successful(fleet(&h, &["--resume", "live-session"]));

    assert_only_focus(&h, PANE);
}

#[test]
fn resume_by_id_on_herdr_restored_pane_focuses_pane_without_spawning() {
    let h = harness("resume-restored");
    let store = ledger(&h);
    let id = seed_session(&store, &h.project, "restored-session", Some(PANE), None);
    workers::agent_started(store.conn(), &id, dead_pid(&h), Some(1)).unwrap();
    pane_with_session(&h, "restored", "restored-session");

    successful(fleet(&h, &["--resume", "restored-session"]));

    assert_only_focus(&h, "restored:p1");
}

#[test]
fn fleet_all_lists_cross_project_and_old_sessions_and_errors_on_missing_folder() {
    let h = harness("resume-all");
    let store = ledger(&h);
    let missing = h.project.with_file_name("deleted-project");
    fs::create_dir(&missing).unwrap();
    let missing = missing.canonicalize().unwrap();
    let project = runs::root_key(&h.project);
    let old = seed_session(&store, &h.project, "old-session", None, None);
    store
        .conn()
        .execute(
            "UPDATE workers SET started_at = '2000-01-01T00:00:00Z',
         spawned_at = '2000-01-01T00:00:00Z' WHERE worker_id = ?1",
            [&old],
        )
        .unwrap();
    seed_session(&store, &missing, "missing-session", None, None);
    fs::remove_dir(&missing).unwrap();

    let listed = successful(h.run(&["fleet", "--no-update", "--all"]));
    assert!(!listed.contains('\x1b'), "{listed}");
    let unwrapped: String = listed
        .lines()
        .map(str::trim)
        .collect::<String>()
        .replace("dir: ", "dir:");
    assert!(unwrapped.contains(&format!("dir:{project}")), "{listed}");
    assert!(
        unwrapped.contains(&format!("dir:{}", missing.display())),
        "{listed}"
    );
    assert!(listed.contains("old-session"), "{listed}");
    assert!(workspace_creates(&h).is_empty());

    let refused = failure(h.run(&["fleet", "--no-update", "--resume", "missing-session"]));
    assert!(refused.contains(missing.to_str().unwrap()), "{refused}");
    assert!(refused.contains("no longer exists"), "{refused}");
    assert!(workspace_creates(&h).is_empty());
}

#[test]
fn resume_by_id_uses_the_session_project_from_another_folder() {
    let h = harness("resume-cross");
    let store = ledger(&h);
    let transcript = write_transcript(&h, "other-project");
    seed_session(&store, &h.project, "other-project", None, Some(&transcript));
    let other = h.root.join("other");
    fs::create_dir(&other).unwrap();
    let output = h
        .horch(&[
            "fleet",
            "--no-update",
            "--resume",
            "other-project",
            "--cwd",
            other.to_str().unwrap(),
        ])
        .current_dir(&other)
        .stdin(Stdio::null())
        .output()
        .unwrap();

    successful(output);

    assert_eq!(fleet_workspace_roots(&h), [runs::root_key(&h.project)]);
}

#[test]
fn non_tty_fleet_start_emits_plain_80_column_summary_once_and_starts_without_prompting() {
    let mut h = harness("resume-static");
    h.state = h
        .root
        .join("fleet start output keeps the full path to the session records on one line");
    fs::create_dir_all(&h.state).unwrap();
    let records = h.state.join(horch_core::execution::store::STATE_DB);
    let records = records.to_str().unwrap();
    let store = ledger(&h);
    for n in 1..=6 {
        seed_session(&store, &h.project, &format!("session-{n}"), None, None);
    }

    let stdout = successful(fleet(&h, &[]));

    assert_eq!(stdout.matches("last 5 of 6").count(), 1, "{stdout}");
    assert!(!stdout.contains('\x1b'), "{stdout}");
    assert_eq!(fleet_workspace_roots(&h), [h.project.to_str().unwrap()]);
    let wide: Vec<_> = stdout
        .lines()
        .filter(exceeds_80_columns)
        .filter(|line| *line != records && line.split_whitespace().count() != 1)
        .collect();
    assert!(wide.is_empty(), "lines wider than 80 columns: {wide:#?}");
    assert!(stdout.lines().any(|line| line == records), "{stdout}");
    assert!(
        stdout.contains("horch ledger task '<task>' --persona <teammate>"),
        "{stdout}"
    );
    assert!(stdout.contains("horch spawn <teammate>"), "{stdout}");
}

#[test]
fn interrupted_resume_requeues_dead_worker_tasks_before_launching() {
    let h = harness("resume-requeue");
    let store = ledger(&h);
    let transcript = write_transcript(&h, "interrupted-session");
    let id = seed_session(
        &store,
        &h.project,
        "interrupted-session",
        Some(PANE),
        Some(&transcript),
    );
    let task_id = seed_interrupted_task(&h, &store, &id);

    successful(fleet(&h, &["--resume", "interrupted-session"]));

    let task = tasks::get(store.conn(), &task_id).unwrap();
    assert_eq!(task.status, "queued");
    assert_eq!(task.current_worker_id, None);
    let (_, launch) = pane_launch(&h);
    assert!(
        launch.contains("interrupted-session") && launch.contains("--resume"),
        "{launch}"
    );
}

#[test]
fn resume_by_id_refuses_unknown_process_identity_without_a_terminal() {
    let h = harness("resume-unknown");
    let store = ledger(&h);
    let child = sleeper(&h);
    let id = seed_session(&store, &h.project, "unknown-session", None, None);
    workers::agent_started(store.conn(), &id, child.0.id(), None).unwrap();

    let refused = failure(fleet(&h, &["--resume", "unknown-session"]));

    assert!(
        refused.contains("process identity is unavailable"),
        "{refused}"
    );
    assert!(workspace_creates(&h).is_empty());
}

fn harness(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    h.set("HORCH_LEDGER_DB", ledger_path(&h).to_string_lossy());
    h.set("HORCH_DATA_DIR", h.root.join("data").to_string_lossy());
    h.set("HORCH_BACKEND", "herdr");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h.set("HORCH_NO_WATCHDOG", "1").set("HORCH_NO_WAKE", "1");
    h
}

fn ledger_path(h: &Harness) -> PathBuf {
    h.root.join("ledger.sqlite3")
}

fn ledger(h: &Harness) -> Store {
    Store::open(&ledger_path(h)).unwrap()
}

fn fleet(h: &Harness, options: &[&str]) -> Output {
    h.horch(&["fleet", "--no-update", "--cwd", h.project.to_str().unwrap()])
        .args(options)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn seed_session(
    store: &Store,
    root: &Path,
    session: &str,
    pane: Option<&str>,
    transcript: Option<&Path>,
) -> String {
    workers::insert_orchestrator(
        store.conn(),
        &workers::NewOrchestrator {
            project_root: runs::root_key(root),
            persona: "orchestrator".into(),
            harness: Some("claude".into()),
            model: Some("opus".into()),
            effort: None,
            workspace_id: pane.map(|_| "w1".into()),
            pane_id: pane.map(str::to_owned),
            legacy_record_id: None,
            session_id: Some(session.into()),
            transcript_path: transcript.map(|path| path.to_str().unwrap().into()),
            resumed_from_session: None,
            previous_worker_id: None,
            backend: Backend::Herdr,
        },
    )
    .unwrap()
}

fn seed_interrupted_task(h: &Harness, store: &Store, orchestrator: &str) -> String {
    let conn = store.conn();
    let run = runs::create(
        conn,
        &h.project,
        &runs::NewRun {
            slug: "interrupted".into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        },
    )
    .unwrap();
    runs::set_orchestrator(conn, &run.run_id, orchestrator).unwrap();
    let ticket = h.project.join("test-ticket.md");
    fs::write(&ticket, "# Interrupted task\n").unwrap();
    let task = tasks::add(
        conn,
        &run,
        &tasks::NewTask::work("Interrupted task", ticket.to_str().unwrap(), "opus"),
        Actor::Orchestrator,
    )
    .unwrap();
    let worker = workers::insert(
        conn,
        &workers::NewWorker {
            run_id: run.run_id,
            persona: "opus".into(),
            backend: Backend::Herdr,
            ..Default::default()
        },
    )
    .unwrap();
    workers::agent_started(conn, &worker, dead_pid(h), Some(1)).unwrap();
    tasks::claim(conn, &worker).unwrap();
    let held = tasks::get(conn, &task.task_id).unwrap();
    assert_eq!(held.status, "running");
    assert_eq!(held.current_worker_id.as_deref(), Some(worker.as_str()));
    task.task_id
}

fn pane_with_session(h: &Harness, workspace: &str, session: &str) {
    h.seed_workspaces(&[(workspace, "orchestrator fixture", 1)]);
    let state_file = h.log.with_extension("log.state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&state_file).unwrap()).unwrap();
    state["workspaces"][0]["panes"][0]["agent"] = json!("claude");
    state["workspaces"][0]["panes"][0]["agent_session"] = json!({"session_id": session});
    fs::write(state_file, state.to_string()).unwrap();
}

struct SleepChild(Child);

impl Drop for SleepChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sleeper(h: &Harness) -> SleepChild {
    let mut sleep = Command::new("/bin/sleep");
    h.seal(&mut sleep);
    SleepChild(sleep.arg("60").spawn().unwrap())
}

fn dead_pid(h: &Harness) -> u32 {
    let child = sleeper(h);
    let pid = child.0.id();
    drop(child);
    pid
}

fn write_transcript(h: &Harness, session: &str) -> PathBuf {
    let path = h.tmp.join(format!("{session}.jsonl"));
    let message = json!({
        "type": "user",
        "sessionId": session,
        "message": {"role": "user", "content": "Continue the plan."},
    });
    fs::write(&path, format!("{message}\n")).unwrap();
    path
}

fn clear_session(h: &Harness, worker: &str, transcript: &Path) {
    let payload = h.tmp.join("session-start.json");
    let input = json!({"session_id": CLEARED, "transcript_path": transcript});
    fs::write(&payload, input.to_string()).unwrap();
    let output = h
        .horch(&["hook", "session-start", "--worker-id", worker])
        .env("HERDR_PANE_ID", PANE)
        .stdin(fs::File::open(payload).unwrap())
        .output()
        .unwrap();
    successful(output);
}

fn run_pane_launch(h: &Harness) {
    let (pane, line) = pane_launch(h);
    let mut command = Command::new("/bin/sh");
    h.seal(&mut command);
    let output = command
        .args(["-c", &line])
        .env("HERDR_PANE_ID", pane)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    successful(output);
}

fn pane_launch(h: &Harness) -> (String, String) {
    calls(h, "herdr")
        .iter()
        .rev()
        .find_map(|args| orchestrator_launch(args))
        .expect("fake Herdr received an orchestrator pane launch")
}

fn orchestrator_launch(args: &[String]) -> Option<(String, String)> {
    match args {
        [noun, verb, pane, line]
            if noun == "pane" && verb == "run" && line.contains("pane-launch") =>
        {
            Some((pane.clone(), line.clone()))
        }
        _ => None,
    }
}

fn calls(h: &Harness, fake: &str) -> Vec<Vec<String>> {
    h.calls_of(fake)
        .into_iter()
        .map(|call| serde_json::from_value(call["argv"].clone()).unwrap())
        .collect()
}

fn workspace_creates(h: &Harness) -> Vec<Vec<String>> {
    calls(h, "herdr")
        .into_iter()
        .filter(|args| is_workspace_create(args))
        .collect()
}

fn is_workspace_create(args: &[String]) -> bool {
    matches!(args, [noun, verb, ..] if noun == "workspace" && verb == "create")
}

fn fleet_workspace_roots(h: &Harness) -> Vec<String> {
    workspace_creates(h)
        .into_iter()
        .filter_map(|args| workspace_root(&args))
        .collect()
}

fn workspace_root(args: &[String]) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == "--cwd")
        .map(|pair| pair[1].clone())
}

fn assert_only_focus(h: &Harness, pane: &str) {
    let calls = calls(h, "herdr");
    assert!(
        calls.iter().any(|args| args == &["agent", "focus", pane]),
        "{calls:?}"
    );
    assert!(workspace_creates(h).is_empty(), "{calls:?}");
}

fn is_cleared_session(row: &Value) -> bool {
    row["kind"] == "orchestrator" && row["session_id"] == CLEARED
}

fn resumed_cleared_session(args: &[String]) -> bool {
    args.windows(2).any(|pair| pair == ["--resume", CLEARED])
}

fn exceeds_80_columns(line: &&str) -> bool {
    line.chars().count() > 80
}

fn successful(output: Output) -> String {
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{}\n{stdout}\n{stderr}",
        output.status
    );
    stdout
}

fn failure(output: Output) -> String {
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    stderr
}
