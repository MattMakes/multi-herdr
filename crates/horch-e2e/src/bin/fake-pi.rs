use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;

use horch_e2e::harness::PI_MODEL;
use horch_e2e::{hang, say, scenario, scenario_has, write_skills_report, Call};
use serde_json::{json, Value};

fn main() {
    let mut call = Call::start("pi");
    if let Ok(commands) = std::env::var("HORCH_PI_HOOKS") {
        call.extra.insert("hook_commands".into(), json!(commands));
    }
    let code = if scenario() == "crash" {
        eprintln!("pi: Node.js 22.19 or newer is required");
        1
    } else if call.argv == ["update", "--self"] {
        update(&call)
    } else if call.argv.iter().any(|a| a == "--version") {
        say("0.85.1");
        0
    } else if call.argv == ["--list-models"] {
        let (provider, model) = PI_MODEL;
        say(&format!("provider model\n{provider} {model}"));
        0
    } else {
        if scenario_has("inspect_skills") {
            let end = call
                .argv
                .iter()
                .position(|a| a == "--")
                .unwrap_or(call.argv.len());
            let mut dirs = Vec::new();
            let mut flags = Vec::new();
            for pair in call.argv[..end].windows(2).filter(|w| w[0] == "--skill") {
                dirs.push(PathBuf::from(&pair[1]));
                flags.extend(pair.iter().cloned());
            }
            write_skills_report("pi", &dirs, json!({ "flags": flags }));
        }
        if scenario_has("run_hook") {
            run_hook(&mut call);
            if scenario_has("stay") {
                call.flush();
                hang();
            }
        }
        0
    };
    call.flush();
    std::process::exit(code);
}

fn constant(source: &str, prefix: &str) -> Option<Value> {
    let line = source.lines().find_map(|l| l.strip_prefix(prefix))?;
    serde_json::from_str(line.trim_end().strip_suffix(';')?).ok()
}

fn run_hook(call: &mut Call) {
    let source = call
        .argv
        .windows(2)
        .filter(|w| w[0] == "--extension")
        .map(|w| PathBuf::from(&w[1]))
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("horch-journal-"))
        })
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let horch =
        constant(&source, "const HORCH: string = ").and_then(|v| v.as_str().map(str::to_string));
    let extra = constant(&source, "const EXTRA: string[] = ").and_then(|v| {
        v.as_array()?
            .iter()
            .map(|a| a.as_str().map(str::to_string))
            .collect::<Option<Vec<String>>>()
    });
    let (Some(horch), Some(extra)) = (horch, extra) else {
        call.violate("run_hook: no horch journal --extension with HORCH and EXTRA");
        return;
    };
    let mut args = vec!["hook", "record", "--harness", "pi", "--event", "tool_start"]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    args.extend(extra);
    let cwd = std::env::current_dir().unwrap_or_default();
    let payload = json!({"type": "tool_execution_start", "tool_call_id": "fake-pi-call",
                         "tool_name": "read", "session_id": "fake-pi-session", "cwd": cwd});
    let mut child = match std::process::Command::new(&horch)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            call.violate(format!("run_hook: cannot start {horch}: {e}"));
            return;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.to_string().as_bytes());
    }
    let status = child.wait().ok().and_then(|s| s.code());
    call.extra
        .insert("hook_command".into(), json!([vec![horch], args].concat()));
    call.extra.insert("hook_status".into(), json!(status));
}

fn update(call: &Call) -> ! {
    call.flush();
    if horch_e2e::scenario_has("update_fail:pi") {
        eprintln!("\u{1b}[31merror: pi update failed: network unreachable\u{1b}[0m");
        std::process::exit(1);
    }
    if horch_e2e::scenario_has("update_hang:pi") {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    horch_e2e::say("pi 0.85.1 is up to date");
    std::process::exit(0);
}
