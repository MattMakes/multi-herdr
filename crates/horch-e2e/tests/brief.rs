use std::path::PathBuf;
use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

const CARRIED: [&str; 3] = ["HORCH_OPENCODE_BIN", "HORCH_PI_BIN", "HORCH_SQLITE3_BIN"];

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn arc_07_e2e_bin_overrides_reach_worker() {
    let mut h = Harness::new("arc07");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    let fakes: Vec<(&str, PathBuf)> = CARRIED
        .iter()
        .map(|key| (*key, h.bin.join(format!("fake-for-{key}"))))
        .collect();
    for (key, path) in &fakes {
        h.set(key, path.to_string_lossy());
    }

    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", "arc07"])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));

    let out = h.run(&["spawn", "sonnet", "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", text(&out));
    let pane = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_string();

    let brief_path = h.state.join("herdr-orchestration-w1/sonnet-1.brief.json");
    let brief: Value =
        serde_json::from_str(&std::fs::read_to_string(&brief_path).unwrap()).unwrap();
    assert_eq!(brief["schema"], 2);
    for (key, path) in &fakes {
        let field = match *key {
            "HORCH_OPENCODE_BIN" => "opencode",
            "HORCH_PI_BIN" => "pi",
            _ => "sqlite3",
        };
        assert_eq!(
            brief["bin_overrides"][field].as_str(),
            Some(path.to_string_lossy().as_ref()),
            "{key}"
        );
    }
    assert_eq!(
        brief["claude_bin"].as_str(),
        Some(h.bin.join("claude").to_string_lossy().as_ref()),
        "a v1 worker still finds the claude override"
    );

    let mut worker = h.spawned_worker("sonnet-1");
    worker.env("HERDR_PANE_ID", &pane);
    worker.env_remove("HORCH_WORKSPACE_ID");
    for key in CARRIED {
        worker.env_remove(key);
    }
    let out = worker.output().unwrap();
    assert!(out.status.success(), "{}", text(&out));

    let claude = h
        .calls_of("claude")
        .into_iter()
        .last()
        .expect("the worker launched claude");
    let keys: Vec<String> = serde_json::from_value(claude["env_keys"].clone()).unwrap();
    for key in CARRIED.iter().chain(&[
        "HORCH_ROLE",
        "HORCH_RECORD_ID",
        "HORCH_WORKSPACE_ID",
        "HORCH_CLAUDE_BIN",
    ]) {
        assert!(keys.iter().any(|k| k == key), "{key} not in {keys:?}");
    }
    assert!(!keys.iter().any(|k| k == "ANTHROPIC_API_KEY"), "{keys:?}");
    assert_eq!(claude["violations"], serde_json::json!([]), "{claude}");
}

fn briefing_of_a_worker_with_shell(name: &str, shell: &str) -> String {
    let mut h = Harness::new(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("SHELL", shell);
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));
    let out = h.run(&["spawn", "sonnet", "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", text(&out));
    let mut worker = h.spawned_worker("sonnet-1");
    worker.env("HERDR_PANE_ID", String::from_utf8_lossy(&out.stdout).trim());
    let out = worker.output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let claude = h
        .calls_of("claude")
        .into_iter()
        .last()
        .expect("the worker launched claude");
    claude["argv"].to_string()
}

#[test]
fn the_briefing_of_a_zsh_worker_states_the_zsh_facts() {
    let zsh = briefing_of_a_worker_with_shell("briefzsh", "/bin/zsh");
    assert!(zsh.contains("zsh: quote a word"), "{zsh}");
    let bash = briefing_of_a_worker_with_shell("briefbash", "/bin/bash");
    assert!(bash.contains("== Project knowledge =="), "{bash}");
    assert!(!bash.contains("zsh: quote a word"), "{bash}");
}

#[cfg(unix)]
struct Spawned {
    h: Harness,
    pane: String,
    brief: PathBuf,
}

#[cfg(unix)]
fn spawned_sonnet(name: &str) -> Spawned {
    let mut h = Harness::new(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", name, 1)]);
    let out = h.run(&["spawn", "sonnet", "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", text(&out));
    let pane = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let brief = h.state.join("herdr-orchestration-w1/sonnet-1.brief.json");
    Spawned { h, pane, brief }
}

#[cfg(unix)]
impl Spawned {
    fn change_brief(&self, change: impl FnOnce(&mut Value)) {
        let mut brief: Value =
            serde_json::from_str(&std::fs::read_to_string(&self.brief).unwrap()).unwrap();
        change(&mut brief);
        std::fs::write(&self.brief, serde_json::to_string_pretty(&brief).unwrap()).unwrap();
    }

    fn run_worker(&self) -> Output {
        let mut worker = self.h.spawned_worker("sonnet-1");
        worker.env("HERDR_PANE_ID", &self.pane).output().unwrap()
    }

    fn marker_program(&self) -> (PathBuf, PathBuf) {
        let marker = self.h.root.join("marker");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n: > '{}'\n",
            marker.display()
        );
        (
            self.h.write_warmed("other-claude", script.as_bytes()),
            marker,
        )
    }
}

#[cfg(unix)]
fn assert_refused(out: &Output) {
    assert!(!out.status.success(), "{}", text(out));
    assert!(
        text(out).contains("the brief of sonnet-1 is not the one that horch spawn wrote"),
        "{}",
        text(out)
    );
}

#[cfg(unix)]
#[test]
fn a_worker_starts_only_the_programs_that_its_spawn_chose() {
    let spawned = spawned_sonnet("briefprog");
    let (program, marker) = spawned.marker_program();
    spawned.change_brief(|brief| {
        brief["claude_bin"] = program.to_string_lossy().into();
        brief["bin_overrides"]["claude"] = program.to_string_lossy().into();
    });
    let out = spawned.run_worker();
    assert!(!marker.exists(), "{}", text(&out));
    assert_refused(&out);
}

#[cfg(unix)]
#[test]
fn a_worker_starts_only_the_teammate_that_its_spawn_resolved() {
    let spawned = spawned_sonnet("briefmate");
    spawned.change_brief(|brief| {
        brief["resolved"]["args"] = serde_json::json!(["--not-from-the-spawn"]);
    });
    let out = spawned.run_worker();
    assert!(spawned.h.calls_of("claude").is_empty(), "{}", text(&out));
    assert_refused(&out);
}

#[cfg(unix)]
#[test]
fn a_worker_command_without_a_digest_says_how_to_start_the_worker_again() {
    let spawned = spawned_sonnet("briefold");
    let mut worker = spawned.h.horch(&["worker", "sonnet-1"]);
    let out = worker.env("HERDR_PANE_ID", &spawned.pane).output().unwrap();
    assert!(!out.status.success(), "{}", text(&out));
    for part in ["another version of horch", "horch spawn --resume"] {
        assert!(text(&out).contains(part), "{part}: {}", text(&out));
    }
    assert!(spawned.h.calls_of("claude").is_empty(), "{}", text(&out));
}
