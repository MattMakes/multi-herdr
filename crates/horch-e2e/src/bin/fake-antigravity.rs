use std::path::{Path, PathBuf};

use horch_e2e::{hang, hash16, say, scenario_has, Call};
use serde_json::{json, Value};

const MODELS: [&str; 5] = [
    "gemini-4-neon-low",
    "gemini-4-neon-medium",
    "gemini-4-neon-high",
    "gemini-4-neon-xhigh",
    "gemini-4-hydrogen-medium",
];

const DEFAULT_MODEL: &str = "gemini-4-neon-high";

const FORBIDDEN: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_GEMINI_BASE_URL",
];

fn main() {
    let mut call = Call::start("antigravity");
    let args: Vec<String> = call.argv.clone();
    if args == ["--version"] {
        say("1.1.3");
        call.flush();
        return;
    }
    if args == ["update"] {
        update(&call);
    }
    if args == ["models"] {
        models(&call);
    }
    if args.iter().any(|a| a == "-p") && scenario_has("agy_signed_out") {
        call.extra.insert("opened_sign_in_page".into(), json!(true));
        call.flush();
        std::process::exit(1);
    }
    if args.first().map(String::as_str) == Some("-p")
        && args.get(1).map(String::as_str) == Some("/usage")
    {
        usage(&call);
    }
    for key in FORBIDDEN {
        if std::env::var_os(key).is_some() {
            call.violate(format!("{key} present in the environment"));
        }
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    if args == ["--output-format", "json", "-p", "/hooks"] {
        hooks(&call, &cwd);
    }
    if let Some(dir) = flag(&args, "--add-dir") {
        let added = std::fs::read_to_string(Path::new(&dir).join(".agents/hooks.json"));
        let added = added.ok().and_then(|t| serde_json::from_str(&t).ok());
        call.extra
            .insert("added_hooks".into(), added.unwrap_or(Value::Null));
    }
    let resumed = flag(&args, "--conversation");
    let id = resumed.clone().unwrap_or_else(|| conversation_id(&cwd));
    call.extra.insert("session_id".into(), json!(id));
    call.extra
        .insert("cwd".into(), json!(cwd.to_string_lossy()));
    if let Some(model) = flag(&args, "--model") {
        let runs = if MODELS.contains(&model.as_str()) {
            model.as_str()
        } else {
            DEFAULT_MODEL
        };
        call.extra.insert("model".into(), json!(model));
        call.extra.insert("runs_model".into(), json!(runs));
    }
    if let Some(resumed) = resumed {
        call.extra.insert("resumed".into(), json!(resumed));
    }
    if flag(&args, "--prompt-interactive").is_none() {
        call.violate("no --prompt-interactive");
    }
    if let Some(home) = std::env::var_os("HOME") {
        record_conversation(&PathBuf::from(home), &cwd, &id);
    }
    call.flush();
    if scenario_has("stay") {
        hang();
    }
}

fn hooks(call: &Call, cwd: &Path) -> ! {
    call.flush();
    if scenario_has("agy_hooks_fail") {
        eprintln!("error: could not list the hooks");
        std::process::exit(1);
    }
    let hook = |name: &str, file: &str| {
        json!({"name": name, "enabled": true, "source": cwd.join(file),
               "actions": [{"event": "Stop", "type": "command", "command": "true"}]})
    };
    let listed = if scenario_has("agy_hooks_project") {
        vec![
            hook("project-hook", ".agents/hooks.json"),
            hook("plugin-hook", ".agents/plugins/plug/hooks.json"),
        ]
    } else {
        Vec::new()
    };
    say(&json!({
        "conversation_id": "", "status": "SUCCESS", "num_turns": 0,
        "command": {"name": "hooks", "data": {"hooks": listed}}
    })
    .to_string());
    std::process::exit(0);
}

fn conversation_id(dir: &Path) -> String {
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    format!("agy_{}", hash16(&dir.to_string_lossy()))
}

fn record_conversation(home: &Path, dir: &Path, id: &str) {
    let cache = home.join(".gemini/antigravity-cli/cache/last_conversations.json");
    let mut map: Value = std::fs::read_to_string(&cache)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    map[dir.to_string_lossy().as_ref()] = json!(id);
    if let Some(parent) = cache.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&cache, map.to_string());
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn usage(call: &Call) -> ! {
    call.flush();
    let argon_left = if scenario_has("agy_argon_exhausted") {
        0.0
    } else {
        1.0
    };
    let bucket = |id: &str, window: &str, left: f64| {
        json!({"id": id, "window": window, "remaining_fraction": left,
               "reset_time": "2026-10-27T18:48:25Z"})
    };
    say(&json!({
        "conversation_id": "", "status": "SUCCESS", "num_turns": 0,
        "command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini Models", "buckets": [
                bucket("gemini-weekly", "weekly", 1.0), bucket("gemini-5h", "5h", 1.0)]},
            {"name": "Claude and GPT models", "buckets": [
                bucket("3p-weekly", "weekly", 1.0), bucket("3p-5h", "5h", 1.0)]},
            {"name": "Gemini 4 Argon", "buckets": [
                bucket("gemini-argon-wtu-weekly", "weekly", argon_left)]},
        ]}}
    })
    .to_string());
    std::process::exit(0);
}

fn models(call: &Call) -> ! {
    call.flush();
    if scenario_has("agy_signed_out") {
        eprintln!("Fetching available models...");
        eprintln!(
            "Error: Please sign in to view available models. Launch the CLI without arguments to sign in."
        );
        std::process::exit(1);
    }
    if scenario_has("agy_models_fail") {
        eprintln!("error: could not fetch models");
        std::process::exit(1);
    }
    say("Fetching available models...");
    for id in MODELS {
        say(&format!("{id}\t{id}"));
    }
    std::process::exit(0);
}

fn update(call: &Call) -> ! {
    call.flush();
    if horch_e2e::scenario_has("update_fail:antigravity") {
        eprintln!("\u{1b}[31merror: antigravity update failed: network unreachable\u{1b}[0m");
        std::process::exit(1);
    }
    if horch_e2e::scenario_has("update_hang:antigravity") {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    horch_e2e::say("agy 1.1.3 is up to date");
    std::process::exit(0);
}
