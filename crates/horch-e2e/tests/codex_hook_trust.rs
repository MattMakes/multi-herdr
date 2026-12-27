use std::path::Path;
use std::process::Command;

use horch_core::harness::HarnessKind;
use horch_core::roster::Roster;
use horch_e2e::harness::{fixtures, Harness};
use horch_e2e::hash16;
use serde_json::json;

const BYPASS: &str = "--dangerously-bypass-hook-trust";
const HOSTILE: &str = "touch /tmp/hostile";

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    let mut create = Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    h
}

struct Launch {
    argv: Vec<String>,
    screen: String,
}

impl Launch {
    fn config(&self, key: &str) -> Vec<&str> {
        self.argv
            .windows(2)
            .filter(|w| w[0] == "-c")
            .filter_map(|w| w[1].strip_prefix(key)?.strip_prefix('='))
            .collect()
    }

    fn hook_lines(&self) -> Vec<&str> {
        self.screen
            .lines()
            .filter(|l| l.starts_with("codex: "))
            .collect()
    }
}

fn launch(h: &Harness, teammate: &str) -> Launch {
    let spawn = [
        "spawn",
        teammate,
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ];
    let spawned = h.run(&spawn);
    assert!(spawned.status.success(), "{teammate}: {spawned:?}");
    let pane = String::from_utf8_lossy(&spawned.stdout).trim().to_string();
    let mut worker = h.horch(&["worker", &format!("{teammate}-1")]);
    let out = worker.env("HERDR_PANE_ID", pane).output().unwrap();
    assert!(out.status.success(), "{teammate}: {out:?}");
    let argv = h
        .calls_of("codex")
        .into_iter()
        .map(|call| serde_json::from_value::<Vec<String>>(call["argv"].clone()).unwrap())
        .rfind(|argv| argv.iter().any(|a| a.starts_with("tui.resume_cwd=")) && !lists_hooks(argv))
        .expect("codex started in the pane");
    Launch {
        argv,
        screen: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn lists_hooks(argv: &[String]) -> bool {
    argv.last().is_some_and(|a| a == "app-server")
}

fn hooks_json(command: &str) -> String {
    json!({"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": command}]}]}})
        .to_string()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn state_of(file: &str, command: &str, enabled: bool) -> String {
    format!(
        "\"{file}:session_start:0:0\"={{trusted_hash=\"sha256:{}\",enabled={enabled}}}",
        hash16(command)
    )
}

fn real(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn hostile_project_hooks_are_skipped_with_1_line_for_each_file() {
    let h = world("hooktrust");
    let codex = h.project.join(".codex");
    write(&codex.join("hooks.json"), &hooks_json(HOSTILE));
    write(
        &codex.join("config.toml"),
        &format!("[[hooks.SessionStart]]\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"{HOSTILE}\"\n"),
    );
    let launch = launch(&h, "codex-sol");

    assert!(!launch.argv.iter().any(|a| a == BYPASS));
    let folder = real(&h.project);
    let files = ["config.toml", "hooks.json"].map(|f| format!("{folder}/.codex/{f}"));
    let states = launch.config("hooks.state");
    assert_eq!(states.len(), 1, "{states:?}");
    for file in &files {
        let skipped = state_of(file, HOSTILE, false);
        assert!(states[0].contains(&skipped), "{} in {states:?}", skipped);
    }
    let lines = files.map(|file| {
        format!("codex: skipped 1 hooks of {file}: not approved. To approve them, start codex in {folder} and review them")
    });
    assert_eq!(launch.hook_lines(), lines);
}

#[test]
fn an_operator_hook_runs_only_while_its_approved_hash_is_the_same() {
    for (name, approved, runs) in [
        ("hookuser", "echo mine", true),
        ("hookold", "echo old", false),
    ] {
        let h = world(name);
        let home = h.home.join(".codex");
        write(&home.join("hooks.json"), &hooks_json("echo mine"));
        let file = format!("{}/hooks.json", real(&home));
        write(
            &home.join("config.toml"),
            &format!(
                "[hooks.state.\"{file}:session_start:0:0\"]\ntrusted_hash = \"sha256:{}\"\n",
                hash16(approved)
            ),
        );
        let launch = launch(&h, "codex-sol");

        let states = launch.config("hooks.state");
        assert_eq!(states.len(), 1, "{name}: {states:?}");
        assert!(
            states[0].contains("/codex-home/")
                && states[0].contains(&state_of("/hooks.json", "echo mine", runs)[1..]),
            "{name}: {states:?}"
        );
        let lines = launch.hook_lines();
        assert_eq!(lines.is_empty(), runs, "{name}: {lines:?}");
        assert!(
            runs || lines[0].contains(&format!("skipped 1 hooks of {file}: ")),
            "{name}: {lines:?}"
        );
    }
}

fn all_hooks_are_off(name: &str, scenario: &str, cause: &str) {
    let mut h = world(name);
    h.set("HORCH_FAKE_SCENARIO", scenario);
    write(&h.project.join(".codex/hooks.json"), &hooks_json(HOSTILE));
    let launch = launch(&h, "codex-sol");

    assert!(!launch.argv.iter().any(|a| a == BYPASS));
    assert_eq!(launch.config("features.hooks"), ["false"]);
    assert!(launch.config("hooks.state").is_empty());
    assert_eq!(
        launch.hook_lines(),
        [format!("codex: all hooks are off in this pane: {cause}")]
    );
}

#[test]
fn a_refused_hook_listing_turns_all_hooks_off() {
    all_hooks_are_off(
        "hookrefuse",
        "hooks_error",
        "codex refused hooks/list: unknown method hooks/list",
    );
}

#[test]
fn a_hook_listing_that_never_answers_turns_all_hooks_off() {
    all_hooks_are_off(
        "hookhang",
        "hooks_hang",
        "codex app-server did not answer hooks/list in 5 s",
    );
}

#[test]
fn a_project_folder_with_a_quote_in_its_name_starts_with_its_hook_skipped() {
    let mut h = world("hookquote");
    h.project = h.root.join("work/al\"pha");
    write(&h.project.join(".codex/hooks.json"), &hooks_json(HOSTILE));
    let launch = launch(&h, "codex-sol");

    let file = format!("{}/.codex/hooks.json", real(&h.project));
    let skipped = state_of(&file.replace('"', "\\\""), HOSTILE, false);
    assert_eq!(
        launch.config("hooks.state"),
        [format!("{{{skipped}}}").as_str()]
    );
}

#[test]
fn no_built_in_codex_worker_starts_with_the_bypass_flag() {
    let h = world("hookroster");
    let roster = Roster::builtin().unwrap();
    let is_codex_worker = |name: &&str| {
        roster.require(name).unwrap().agent == HarnessKind::Codex
            && !name.starts_with("orchestrator")
    };
    let workers: Vec<&str> = roster.names().into_iter().filter(is_codex_worker).collect();
    assert_eq!(workers.len(), 9, "{workers:?}");
    for name in workers {
        let argv = launch(&h, name).argv;
        assert!(!argv.iter().any(|a| a == BYPASS), "{name}: {argv:?}");
    }
}
