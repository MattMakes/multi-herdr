#![cfg(unix)]

use std::process::Output;

use horch_e2e::harness::{fixtures, wait_for, Harness};
use serde_json::Value;

const NOW: &str = "2026-12-01T10:00:00Z";
const DATE: &str = "2026-12-01";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn fleet(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    )
    .set("HORCH_WORKSPACE_ID", "w1")
    .set("HORCH_NOW", NOW)
    .set("HORCH_TZ_OFFSET", "+00:00")
    .set("HORCH_FAKE_SCENARIO", "exec,stay,run_hook");
    let agy = h.bin.join("agy").to_string_lossy().into_owned();
    h.set("HORCH_ANTIGRAVITY_BIN", agy);
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let out = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out));
    h
}

fn records(h: &Harness) -> Vec<Value> {
    let slug: String = h
        .project
        .to_string_lossy()
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                b as char
            } else {
                '-'
            }
        })
        .collect();
    horch_core::execution::store::ExecutionStore::for_project(&h.state, &slug)
        .stored_json()
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

struct Worker {
    pane: String,
    record_id: String,
    role: String,
}

fn spawn(h: &Harness, teammate: &str) -> Worker {
    let out = h.run(&["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", text(&out));
    let pane = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_string();
    let record = records(h)
        .into_iter()
        .find(|r| r["tier"] == teammate)
        .expect("the spawn wrote a record");
    Worker {
        pane,
        record_id: record["record_id"].as_str().unwrap().to_string(),
        role: record["role"].as_str().unwrap().to_string(),
    }
}

fn done(h: &Harness, w: &Worker) {
    let mut cmd = h.horch(&["done", "finished the work"]);
    cmd.env("HERDR_PANE_ID", &w.pane)
        .env("HORCH_ROLE", &w.role)
        .env("HORCH_RECORD_ID", &w.record_id);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
}

fn hook_lines(h: &Harness) -> Vec<Value> {
    std::fs::read_to_string(h.state.join("telemetry/hooks-2026-12.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn hooked_call(h: &Harness, fake: &str) -> Value {
    wait_for(&format!("a {fake} launch that ran its hook"), || {
        h.calls_of(fake)
            .into_iter()
            .find(|c| c.get("hook_status").is_some())
    })
}

fn day(h: &Harness) -> Value {
    let out = h.run(&["journal", "--json", "--date", DATE]);
    assert!(out.status.success(), "{}", text(&out));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn in_flight_entry(h: &Harness, w: &Worker) -> Value {
    wait_for(&format!("{} in flight in the journal", w.role), || {
        let day = day(h);
        let entries = day["standalone"].as_array().cloned().unwrap_or_default();
        entries
            .into_iter()
            .find(|e| e["role"] == w.role.as_str() && e["in_flight"] == true)
    })
}

fn markdown_line(h: &Harness, w: &Worker) -> String {
    let out = h.run(&["journal", "--date", DATE]);
    assert!(out.status.success(), "{}", text(&out));
    let marker = format!("**{}**", w.role);
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.contains(&marker) && l.contains("last hook"))
        .unwrap_or_else(|| panic!("no in-flight line for {}:\n{}", w.role, text(&out)))
        .to_string()
}

fn no_operator_opt_in(h: &Harness) {
    for rel in [
        ".claude/settings.json",
        ".codex/hooks.json",
        ".pi/agent/extensions/horch-journal.ts",
        ".gemini/config/hooks.json",
    ] {
        assert!(!h.home.join(rel).exists(), "an opt-in file exists: {rel}");
    }
}

fn hooked(name: &str, teammate: &str, fake: &str, tool: &str) -> (Harness, Worker, Value) {
    let h = fleet(name);
    no_operator_opt_in(&h);
    let w = spawn(&h, teammate);
    let call = hooked_call(&h, fake);
    assert!(call["violations"].as_array().unwrap().is_empty(), "{call}");
    assert_eq!(call["hook_status"], 0, "{call}");
    let command = call["hook_command"].to_string();
    for part in [
        format!("hook --harness {fake} --event tool_start"),
        format!("--record-id {}", w.record_id),
    ] {
        assert!(
            command.replace("\",\"", " ").contains(&part),
            "{part} not in {command}"
        );
    }

    let lines = hook_lines(&h);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert_eq!(line["harness"], fake, "{line}");
    assert_eq!(line["kind"], "tool_start", "{line}");
    assert_eq!(line["record_id"], w.record_id.as_str(), "{line}");
    assert_eq!(line["tool_name"], tool, "{line}");

    let entry = in_flight_entry(&h, &w);
    assert_eq!(entry["harness"], fake, "{entry}");
    assert_eq!(entry["live"]["last_tool_name"], tool, "{entry}");
    assert_eq!(entry["live"]["last_hook_at"], NOW, "{entry}");
    assert!(
        markdown_line(&h, &w).contains(&format!("last tool {tool}")),
        "{}",
        markdown_line(&h, &w)
    );
    no_operator_opt_in(&h);
    done(&h, &w);
    (h, w, call)
}

fn argv(call: &Value) -> Vec<String> {
    serde_json::from_value(call["argv"].clone()).unwrap()
}

#[test]
fn a_claude_worker_reports_its_tool_through_the_settings_hook() {
    let (_h, _w, call) = hooked("jl-claude", "sonnet", "claude", "Bash");
    assert!(argv(&call).contains(&"--settings".to_string()), "{call}");
}

#[test]
fn a_codex_worker_reports_its_tool_through_its_private_hooks_file() {
    let (h, _w, call) = hooked("jl-codex", "codex-sol", "codex", "apply_patch");
    assert!(
        argv(&call).contains(&"--dangerously-bypass-hook-trust".to_string()),
        "{call}"
    );
    assert!(
        call["env_keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "CODEX_HOME"),
        "{call}"
    );
    assert!(!h.home.join(".codex/hooks.json").exists());
}

#[test]
fn a_pi_worker_reports_its_tool_through_the_journal_extension() {
    let (h, _w, call) = hooked("jl-pi", "pi", "pi", "read");
    let args = argv(&call);
    let journal = args
        .windows(2)
        .filter(|w| w[0] == "--extension")
        .map(|w| std::path::PathBuf::from(&w[1]))
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("horch-journal-"))
        })
        .unwrap_or_else(|| panic!("no journal --extension: {call}"));
    assert!(journal.starts_with(h.state.join("pi/extensions")), "{call}");
}

fn unhooked(name: &str, teammate: &str, fake: &str) {
    let h = fleet(name);
    let w = spawn(&h, teammate);
    let entry = in_flight_entry(&h, &w);
    assert_eq!(entry["harness"], fake, "{entry}");
    assert_eq!(entry["live"]["last_hook_at"], Value::Null, "{entry}");
    assert_eq!(entry["live"]["last_tool_name"], Value::Null, "{entry}");
    let line = markdown_line(&h, &w);
    assert!(line.contains("last hook - · last tool -"), "{line}");
    assert!(hook_lines(&h).is_empty());
    for call in h.calls_of(fake) {
        assert!(
            !call["argv"].to_string().contains(" hook --harness"),
            "{call}"
        );
    }
    done(&h, &w);
}

#[test]
fn an_opencode_worker_shows_in_the_journal_without_hook_fields() {
    unhooked("jl-opencode", "opencode-pickle", "opencode");
}

#[test]
fn a_prime_worker_shows_in_the_journal_without_hook_fields() {
    unhooked("jl-prime", "prime", "prime");
}

#[test]
fn an_antigravity_worker_shows_in_the_journal_without_hook_fields() {
    unhooked("jl-antigravity", "antigravity", "antigravity");
}
