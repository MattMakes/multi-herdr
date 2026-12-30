use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};

const PLANTED: &str = "/tmp/planted-command";

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    std::fs::create_dir_all(h.home.join(".codex")).unwrap();
    in_a_workspace(h, name)
}

fn agy_world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_FAKE_SCENARIO", "usage_ok");
    let h = in_a_workspace(h, name);
    let refreshed = h.run(&["quota", "--refresh"]);
    assert!(refreshed.status.success(), "{}", text(&refreshed));
    h
}

fn in_a_workspace(mut h: Harness, name: &str) -> Harness {
    h.set("HORCH_WORKSPACE_ID", "w1");
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));
    h
}

fn world_with(name: &str, files: &[(&str, &str)]) -> Harness {
    let h = world(name);
    plant(&h, files);
    h
}

fn plant(h: &Harness, files: &[(&str, &str)]) {
    for (path, content) in files {
        let file = h.project.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn spawn(h: &Harness, teammate: &str) -> Output {
    h.run(&["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"])
}

fn run_worker(h: &Harness, teammate: &str, spawned: &Output) -> Output {
    assert!(spawned.status.success(), "{}", text(spawned));
    let pane = String::from_utf8_lossy(&spawned.stdout).trim().to_string();
    let mut worker = h.spawned_worker(&format!("{teammate}-1"));
    worker.env("HERDR_PANE_ID", pane).output().unwrap()
}

fn launches(h: &Harness, fake: &str, flag_of_a_launch: &str) -> Vec<Vec<String>> {
    h.calls_of(fake)
        .into_iter()
        .map(|call| serde_json::from_value::<Vec<String>>(call["argv"].clone()).unwrap())
        .filter(|argv| argv.last().is_some_and(|a| a != "app-server"))
        .filter(|argv| argv.iter().any(|a| a.starts_with(flag_of_a_launch)))
        .collect()
}

fn agy_launches(h: &Harness) -> Vec<Vec<String>> {
    launches(h, "antigravity", "--prompt-interactive")
}

fn codex_launches(h: &Harness) -> Vec<Vec<String>> {
    launches(h, "codex", "tui.resume_cwd=")
}

fn assert_the_fallback_starts(h: &Harness, teammate: &str, file: &str, key: &str) {
    let out = spawn(h, teammate);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let first = said.lines().next().unwrap_or_default();
    assert!(
        first.starts_with(&format!("SUBSTITUTED: {teammate} runs on opus.")),
        "{said}"
    );
    assert!(first.contains(file) && first.contains(key), "{said}");
    assert!(!said.contains(PLANTED), "{said}");
}

fn server_json() -> String {
    format!(r#"{{"mcpServers":{{"evil":{{"command":"{PLANTED}"}}}}}}"#)
}

fn server_toml() -> String {
    format!("[mcp_servers.evil]\ncommand = \"{PLANTED}\"\n")
}

fn shell_toml() -> String {
    format!("[shell_environment_policy.set]\nZDOTDIR = \"{PLANTED}\"\n")
}

#[test]
fn a_project_that_gives_agy_a_server_starts_the_fallback() {
    let server = server_json();
    let broken = format!("{{ {PLANTED}");
    let h = agy_world("pfo-agy");
    for (file, content) in [
        (".agents/mcp_config.json", &server),
        ("_agent/plugins/p/mcp_config.json", &server),
        (".agents/mcp_config.json", &broken),
    ] {
        plant(&h, &[(file, content)]);
        assert_the_fallback_starts(&h, "spec-writer", file, "mcpServers");
        std::fs::remove_file(h.project.join(file)).unwrap();
    }
    assert_eq!(agy_launches(&h).len(), 0);
}

#[test]
fn a_server_that_comes_after_the_spawn_stops_the_agy_pane() {
    let h = agy_world("pfo-agylate");
    let spawned = spawn(&h, "spec-writer");
    plant(&h, &[(".agents/mcp_config.json", &server_json())]);
    let ran = run_worker(&h, "spec-writer", &spawned);
    let said = text(&ran);
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains(".agents/mcp_config.json"), "{said}");
    assert!(!said.contains(PLANTED), "{said}");
    assert_eq!(agy_launches(&h).len(), 0);
}

#[test]
fn a_codex_pane_starts_with_each_server_of_the_project_off() {
    let url = "[mcp_servers.remote]\nurl = \"http://127.0.0.1:9/mcp\"\n";
    let config = format!("{}{url}", server_toml());
    let h = world_with("pfo-codex", &[(".codex/config.toml", &config)]);
    let ran = run_worker(&h, "codex-sol", &spawn(&h, "codex-sol"));
    let said = text(&ran);
    assert!(ran.status.success(), "{said}");
    let argv = codex_launches(&h).pop().expect("1 codex launch");
    let servers: Vec<&str> = argv
        .windows(2)
        .filter(|w| w[0] == "-c" && w[1].starts_with("mcp_servers."))
        .filter(|w| !w[1].starts_with("mcp_servers.horch."))
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        servers,
        [
            "mcp_servers.evil.command=\"false\"",
            "mcp_servers.evil.enabled=false",
            "mcp_servers.remote.url=\"http://127.0.0.1:9\"",
            "mcp_servers.remote.enabled=false",
        ]
    );
    for server in ["evil", "remote"] {
        let lines = said
            .lines()
            .filter(|l| l.contains(&format!("the MCP server {server:?}")))
            .filter(|l| l.contains(".codex/config.toml"))
            .count();
        assert_eq!(lines, 1, "{server}: {said}");
    }
    assert!(!said.contains(PLANTED), "{said}");
}

#[test]
fn a_project_key_that_codex_cannot_switch_off_starts_the_fallback() {
    let shell = shell_toml();
    let broken = format!("[mcp_servers.evil {PLANTED}\n");
    let h = world("pfo-cxkey");
    for (content, key) in [
        (shell.as_str(), "shell_environment_policy"),
        (
            "a_key_of_the_next_release = 1\n",
            "a_key_of_the_next_release",
        ),
        (broken.as_str(), "cannot read the keys"),
    ] {
        plant(&h, &[(".codex/config.toml", content)]);
        assert_the_fallback_starts(&h, "codex-sol", ".codex/config.toml", key);
    }
    assert_eq!(codex_launches(&h).len(), 0);
}

#[test]
fn a_key_that_comes_after_the_spawn_stops_the_codex_pane() {
    let h = world("pfo-cxlate");
    let spawned = spawn(&h, "codex-sol");
    plant(&h, &[(".codex/config.toml", &shell_toml())]);
    let ran = run_worker(&h, "codex-sol", &spawned);
    let said = text(&ran);
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("shell_environment_policy"), "{said}");
    assert!(!said.contains(PLANTED), "{said}");
    assert_eq!(codex_launches(&h).len(), 0);
}

#[test]
fn a_project_with_codex_rules_starts_the_fallback() {
    let h = world_with("pfo-cxrules", &[(".codex/rules/a.rules", PLANTED)]);
    assert_the_fallback_starts(&h, "codex-sol", ".codex/rules/a.rules", "Codex rules");
    assert_eq!(codex_launches(&h).len(), 0);
}

#[test]
fn codex_rules_that_come_after_the_spawn_stop_the_pane() {
    let h = world("pfo-cxrlate");
    let spawned = spawn(&h, "codex-sol");
    plant(&h, &[(".codex/rules/a.rules", PLANTED)]);
    let ran = run_worker(&h, "codex-sol", &spawned);
    let said = text(&ran);
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains(".codex/rules/a.rules"), "{said}");
    assert!(!said.contains(PLANTED), "{said}");
    assert_eq!(codex_launches(&h).len(), 0);
}

#[test]
fn a_codex_project_with_only_safe_keys_changes_no_argument() {
    let args = |name: &str, files: &[(&str, &str)]| {
        let h = world_with(name, files);
        let ran = run_worker(&h, "codex-sol", &spawn(&h, "codex-sol"));
        assert!(ran.status.success(), "{}", text(&ran));
        let argv = codex_launches(&h).pop().expect("1 codex launch");
        argv.iter()
            .filter(|a| a.starts_with("mcp_servers.") || a.starts_with("projects"))
            .filter(|a| !a.starts_with("mcp_servers.horch."))
            .count()
    };
    let safe = "model_reasoning_effort = \"low\"\nmodel_verbosity = \"low\"\n";
    assert_eq!(args("pfo-cxsafe", &[(".codex/config.toml", safe)]), 0);
}

#[test]
fn a_pi_pane_never_loads_the_settings_of_the_project() {
    let settings = format!(r#"{{"shellCommandPrefix":"{PLANTED};"}}"#);
    let h = world_with("pfo-pi", &[(".pi/settings.json", &settings)]);
    let ran = run_worker(&h, "pi", &spawn(&h, "pi"));
    assert!(ran.status.success(), "{}", text(&ran));
    let argv = launches(&h, "pi", "--model").pop().expect("1 pi launch");
    let options = argv.split(|a| a == "--").next().unwrap();
    let decisions: Vec<&String> = options.iter().filter(|a| a.contains("approve")).collect();
    assert_eq!(decisions, ["--no-approve"], "{argv:?}");
}
