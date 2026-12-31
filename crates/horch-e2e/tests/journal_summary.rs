#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::Duration;

use horch_e2e::harness::{wait_for, Harness};
use serde_json::Value;

const NOW: &str = "2026-12-01T10:00:00Z";
const DATE: &str = "2026-12-01";
const SESSION: &str = "s-operator";
const FIRST_PROMPT: &str = "fix the login redirect";
const SUMMARY: &str = "Fixed the login redirect loop and added a regression test.";
const KEY: &str = "sk-e2e-must-not-reach-claude";
const QUIET: Duration = Duration::from_millis(1500);

struct Collector {
    child: Child,
}

impl Collector {
    fn start(h: &Harness) -> Collector {
        let child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starting horch telemetry");
        Collector { child }
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        let pid = self.child.id();
        if let Some(started) = horch_core::procid::start_time(pid) {
            horch_core::procid::signal_same(pid, started, libc::SIGTERM);
        }
        let _ = self.child.wait();
    }
}

fn hook(h: &Harness, payload: Value) {
    let mut child = h
        .horch(&["hook", "record", "--harness", "claude"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(payload.to_string().as_bytes()).unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

fn ended_session(name: &str, scenario: Option<&str>) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", NOW)
        .set("HORCH_TZ_OFFSET", "+00:00")
        .set("ANTHROPIC_API_KEY", KEY);
    if let Some(scenario) = scenario {
        h.set("HORCH_FAKE_SCENARIO", scenario);
    }
    let cwd = h.project.to_string_lossy().into_owned();
    hook(
        &h,
        serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": SESSION,
                           "cwd": cwd, "prompt": FIRST_PROMPT}),
    );
    hook(
        &h,
        serde_json::json!({"hook_event_name": "PreToolUse", "session_id": SESSION,
                           "cwd": cwd, "tool_name": "Bash", "tool_use_id": "t1"}),
    );
    hook(
        &h,
        serde_json::json!({"hook_event_name": "SessionEnd", "session_id": SESSION, "cwd": cwd}),
    );
    h
}

fn store(h: &Harness) -> PathBuf {
    h.state.join("telemetry/journal-summaries-2026-12.jsonl")
}

fn lines(h: &Harness) -> Vec<Value> {
    std::fs::read_to_string(store(h))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn wait_for_a_line(h: &Harness) -> Value {
    wait_for("a journal summary line", || lines(h).into_iter().next())
}

fn summary_calls(h: &Harness) -> Vec<Value> {
    h.calls_of("claude")
        .into_iter()
        .filter(|c| c.get("digest").is_some())
        .collect()
}

fn operator_entry(h: &Harness) -> Value {
    let out = h.run(&["journal", "--json", "--date", DATE]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let day: Value = serde_json::from_slice(&out.stdout).unwrap();
    let operator = day["operator"].as_array().cloned().unwrap_or_default();
    assert_eq!(operator.len(), 1, "{day}");
    operator[0].clone()
}

#[test]
fn an_ended_operator_session_gets_a_haiku_summary_on_the_subscription_login() {
    let h = ended_session("journal-summary-ok", None);
    let collector = Collector::start(&h);

    let line = wait_for_a_line(&h);
    drop(collector);

    assert_eq!(line["session_id"], SESSION);
    assert_eq!(line["status"], "ok");
    assert_eq!(line["summary"], SUMMARY);
    let mode = std::fs::metadata(store(&h)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let calls = summary_calls(&h);
    assert_eq!(calls.len(), 1, "{calls:?}");
    let call = &calls[0];
    let argv: Vec<&str> = (call["argv"].as_array().unwrap().iter())
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(
        argv,
        [
            "-p",
            "--model",
            "haiku",
            "--setting-sources",
            "",
            "--tools",
            "",
            "--no-session-persistence"
        ]
    );
    assert_eq!(call["hook_skip"], "1");
    assert_eq!(call["cwd_entries"], 0);
    let keys = call["env_keys"].as_array().unwrap();
    assert!(!keys.iter().any(|k| k == "ANTHROPIC_API_KEY"), "{keys:?}");
    let digest = call["digest"].as_str().unwrap();
    assert!(
        digest.contains(&format!("First prompt: {FIRST_PROMPT}\n")),
        "{digest}"
    );
    assert!(digest.contains("Tools: Bash\n"), "{digest}");
    assert_eq!(h.violations(), Vec::<String>::new());

    let entry = operator_entry(&h);
    assert_eq!(entry["summary"], SUMMARY);
    assert_eq!(entry["summary_source"], "model");
}

#[test]
fn a_failed_summary_is_recorded_once_and_the_journal_shows_the_first_prompt() {
    let h = ended_session("journal-summary-fail", Some("summary_fail"));
    let collector = Collector::start(&h);
    let line = wait_for_a_line(&h);
    drop(collector);
    assert_eq!(line["status"], "failed");
    assert!(
        line["error"].as_str().is_some_and(|e| !e.is_empty()),
        "{line}"
    );

    let snapshot = h.state.join("telemetry/snapshot.json");
    std::fs::remove_file(&snapshot).unwrap();
    let again = Collector::start(&h);
    wait_for("a tick of the restarted collector", || {
        snapshot.is_file().then_some(())
    });
    std::thread::sleep(QUIET);
    drop(again);

    assert_eq!(lines(&h).len(), 1);
    assert_eq!(summary_calls(&h).len(), 1);
    let entry = operator_entry(&h);
    assert_eq!(entry["summary"], FIRST_PROMPT);
    assert_eq!(entry["summary_source"], "prompt_fallback");
}
