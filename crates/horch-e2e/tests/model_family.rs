use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

const NOW: &str = "2026-09-28T18:00:00Z";
const SESSION: &str = "01d0e61c-d73e-74a3-837c-b5aade8b1c38";
const FALLBACK: &str = "codex gpt-6.2-sol (sol)";

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let out = h.run(args);
    assert!(out.status.success(), "{args:?}: {}", text(&out));
    String::from_utf8(out.stdout).unwrap()
}

fn world(name: &str, quota: &str) -> Harness {
    let mut h = Harness::new(name);
    let quota = fixtures().join(format!("quota/{quota}.json"));
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_NOW", NOW);
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));
    h
}

struct Spawned {
    pane: String,
    lines: String,
}

fn spawned(h: &Harness, args: &[&str]) -> Spawned {
    let mut full = vec!["spawn"];
    full.extend_from_slice(args);
    full.extend_from_slice(&["--from-pane", "w1:p1", "--no-tile"]);
    let out = h.run(&full);
    assert!(out.status.success(), "{full:?}: {}", text(&out));
    Spawned {
        pane: String::from_utf8_lossy(&out.stdout).trim().to_string(),
        lines: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

#[cfg(unix)]
fn list_in_the_codex_catalog(h: &mut Harness, slug: &str) {
    let catalog = format!(r#"{{"models":[{{"slug":"{slug}","visibility":"list"}}]}}"#);
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = warm ]; then exit 0; fi\n\
         if [ \"$1 $2\" = 'debug models' ]; then echo '{catalog}'; exit 0; fi\n\
         exec '{}' \"$@\"\n",
        h.bin.join("codex").display()
    );
    let bin = h.write_warmed("codex-catalog", script.as_bytes());
    h.set("HORCH_CODEX_BIN", bin.to_string_lossy());
}

#[cfg(unix)]
#[test]
fn a_newer_model_of_the_codex_catalog_reaches_route_and_the_launch_argument() {
    let mut h = world("famcat", "all-ok");
    list_in_the_codex_catalog(&mut h, "gpt-9-sol");
    let route = ok(&h, &["route", "codex-sol", "--json"]);
    let route: Value = serde_json::from_str(&route).unwrap();
    assert_eq!(route["model"], "codex gpt-9-sol (sol)", "{route}");

    let spawn = spawned(&h, &["codex-sol"]);
    assert!(
        spawn.lines.contains("codex gpt-9-sol (sol)"),
        "{}",
        spawn.lines
    );
    let mut worker = h.horch(&["worker", "codex-sol-1"]);
    worker.env("HERDR_PANE_ID", &spawn.pane);
    let out = worker.output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let calls = h.calls_of("codex");
    let launched = calls.iter().any(|c| {
        c["argv"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "model=\"gpt-9-sol\""))
    });
    assert!(launched, "{calls:?}");
}

#[test]
fn route_names_the_model_and_its_family() {
    let h = world("famroute", "all-ok");
    let line = ok(&h, &["route", "codex-sol"]);
    let first = line.lines().next().unwrap();
    assert_eq!(
        first,
        format!("SPAWN: codex-sol runs as itself on {FALLBACK}.")
    );
}

#[test]
fn route_names_the_model_and_family_of_the_substitute() {
    let h = world("famsubr", "claude-exhausted-codex-ok");
    let line = ok(&h, &["route", "researcher"]);
    let first = line.lines().next().unwrap();
    assert!(
        first.starts_with("SUBSTITUTED: researcher runs on codex-sol.")
            && first.ends_with(&format!(" Model: {FALLBACK}.")),
        "{first}"
    );
}

#[test]
fn spawn_and_resume_name_the_model_and_its_family() {
    let h = world("famspawn", "all-ok");
    let fresh = spawned(&h, &["codex-sol"]).lines;
    assert!(
        fresh.contains(&format!("): {FALLBACK}, new session")),
        "{fresh}"
    );
    let id = end_session(&h, "codex-sol");
    let resumed = spawned(&h, &["--resume", &id, "--role", "codex-sol-9"]).lines;
    assert!(
        resumed.contains(&format!("): {FALLBACK}, RESUMING session {SESSION}")),
        "{resumed}"
    );
}

fn end_session(h: &Harness, teammate: &str) -> String {
    let brief = h
        .state
        .join(format!("herdr-orchestration-w1/{teammate}-1.brief.json"));
    let brief: Value = serde_json::from_str(&std::fs::read_to_string(brief).unwrap()).unwrap();
    let id = brief["record_id"].as_str().unwrap().to_string();
    ok(h, &["ledger", "legacy", "set-session", &id, SESSION]);
    ok(h, &["ledger", "legacy", "done", &id, "finished"]);
    id
}

#[test]
fn spawn_names_the_model_and_family_of_the_substitute() {
    let h = world("famsubs", "claude-exhausted-codex-ok");
    let lines = spawned(&h, &["researcher"]).lines;
    assert!(
        lines.contains("spawned researcher-1 (")
            && lines.contains(&format!("): {FALLBACK}, new session")),
        "{lines}"
    );
}

fn claude_launch(name: &str, project_settings: &str) -> (Vec<String>, String) {
    let h = world(name, "all-ok");
    let claude = h.project.join(".claude");
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::write(claude.join("settings.json"), project_settings).unwrap();
    let spawn = spawned(&h, &["sonnet"]);
    let mut worker = h.horch(&["worker", "sonnet-1"]);
    worker.env("HERDR_PANE_ID", &spawn.pane);
    let out = worker.output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let argv = h
        .calls_of("claude")
        .iter()
        .filter_map(|c| c["argv"].as_array().cloned())
        .map(|argv| argv.iter().map(|a| a.as_str().unwrap().into()).collect())
        .find(|argv: &Vec<String>| argv.iter().any(|a| a == "--session-id"))
        .expect("1 claude launch");
    (argv, text(&out))
}

#[test]
fn project_hooks_drop_the_project_settings_of_a_claude_launch() {
    let (argv, said) = claude_launch("claudehooks-off", r#"{"hooks":{"Stop":[]}}"#);
    let at = argv.iter().position(|a| a == "--setting-sources");
    let at = at.unwrap_or_else(|| panic!("{argv:?}"));
    assert_eq!(argv[at + 1], "user");
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.contains("settings.json") && l.contains("sets hooks"))
        .collect();
    assert_eq!(lines.len(), 1, "{said}");
}

#[test]
fn project_hooks_absent_keep_the_project_settings_of_a_claude_launch() {
    let (argv, _) = claude_launch("claudehooks-on", r#"{"env":{"A":"1"}}"#);
    assert!(!argv.iter().any(|a| a == "--setting-sources"), "{argv:?}");
}
