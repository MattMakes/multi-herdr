use std::path::PathBuf;

use horch_e2e::{hang, opencode_session_id, say, scenario_has, write_skills_report, Call};
use serde_json::json;

fn main() {
    let mut call = Call::start("opencode");
    let argv = call.argv.clone();
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let id = opencode_session_id(&cwd);
    match args.as_slice() {
        ["--version"] => say("1.18.33"),
        ["upgrade"] => update(&call),
        ["session", "list", ..] => {
            call.extra.insert("session_id".into(), json!(id));
            say(&json!([{
                "id": id,
                "title": "fake session",
                "updated": now_ms(),
                "created": now_ms(),
                "projectId": "global",
                "directory": cwd.to_string_lossy(),
            }])
            .to_string());
        }
        _ => {
            call.extra.insert("session_id".into(), json!(id));
            call.extra
                .insert("cwd".into(), json!(cwd.to_string_lossy()));
            if let Some(model) = flag(&args, "--model") {
                call.extra.insert("model".into(), json!(model));
            }
            if let Some(resumed) = flag(&args, "--session") {
                call.extra.insert("resumed".into(), json!(resumed));
            }
            if scenario_has("inspect_skills") {
                inspect_skills();
            }
            call.flush();
            if scenario_has("stay") {
                hang();
            }
            return;
        }
    }
    call.flush();
}

fn inspect_skills() {
    let config = std::env::var("OPENCODE_CONFIG_CONTENT").ok();
    let value: serde_json::Value = config
        .as_deref()
        .and_then(|c| serde_json::from_str(c).ok())
        .unwrap_or_default();
    let dirs: Vec<PathBuf> = value["skills"]["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(PathBuf::from))
        .collect();
    write_skills_report(
        "opencode",
        &dirs,
        json!({"env": {"OPENCODE_CONFIG_CONTENT": config}}),
    );
}

fn flag<'a>(args: &[&'a str], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| *a == name)
        .and_then(|i| args.get(i + 1).copied())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn update(call: &Call) -> ! {
    call.flush();
    if horch_e2e::scenario_has("update_fail:opencode") {
        eprintln!("\u{1b}[31merror: opencode update failed: network unreachable\u{1b}[0m");
        std::process::exit(1);
    }
    if horch_e2e::scenario_has("update_hang:opencode") {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    horch_e2e::say("opencode 1.18.33 is up to date");
    std::process::exit(0);
}
