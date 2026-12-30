use std::process::Output;

use horch_e2e::harness::{copy_tree, repo_root, Harness};
use serde_json::{json, Value};

const UNLISTED: &str = "gemini-4-argon";

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn on_unlisted_model(h: &mut Harness, teammates: &[&str]) {
    let roster = h.root.join("roster");
    copy_tree(&repo_root().join("teammates"), &roster);
    for teammate in teammates {
        let file = roster.join(format!("{teammate}.md"));
        let moved: Vec<String> = std::fs::read_to_string(&file)
            .unwrap()
            .lines()
            .map(|l| match l.starts_with("model: ") {
                true => format!("model: {UNLISTED}"),
                false => l.to_string(),
            })
            .collect();
        std::fs::write(&file, moved.join("\n") + "\n").unwrap();
    }
    h.set("HORCH_TEAMMATES_DIR", roster.to_string_lossy());
}

fn world(name: &str, scenario: &str, unlisted: &[&str]) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", scenario);
    on_unlisted_model(&mut h, unlisted);
    for fake in ["claude", "codex", "pi", "ollama"] {
        assert!(std::process::Command::new(h.bin.join(fake))
            .arg("warm")
            .status()
            .unwrap()
            .success());
    }
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));
    let refreshed = h.run(&["quota", "--refresh"]);
    assert!(refreshed.status.success(), "{}", text(&refreshed));
    h
}

fn spawn(h: &Harness, teammate: &str) -> Output {
    h.run(&["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"])
}

fn agy_launches(h: &Harness) -> usize {
    h.calls_of("antigravity")
        .iter()
        .filter(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == "--prompt-interactive"))
        })
        .count()
}

#[test]
fn an_unlisted_agy_model_with_a_fallback_spawns_as_the_fallback() {
    let h = world("agymodel-sub", "usage_ok", &["spec-writer"]);
    let out = spawn(&h, "spec-writer");
    assert!(out.status.success(), "{}", text(&out));
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    assert!(
        first.starts_with("SUBSTITUTED: spec-writer runs on opus.")
            && first.contains(&format!(
                "agy has no model {UNLISTED}: agy models does not list it"
            )),
        "{}",
        text(&out)
    );
    assert_eq!(agy_launches(&h), 0, "no agy pane starts");
}

#[test]
fn an_unlisted_agy_model_without_a_fallback_is_refused() {
    let h = world("agymodel-ref", "usage_ok", &["antigravity"]);
    let out = spawn(&h, "antigravity");
    assert_eq!(out.status.code(), Some(3), "{}", text(&out));
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.starts_with("REFUSED: antigravity cannot start.")
            && said.contains(&format!("agy has no model {UNLISTED}")),
        "{said}"
    );
    assert_eq!(agy_launches(&h), 0, "no agy pane starts");
}

#[test]
fn a_listed_agy_model_runs_as_the_model_it_names() {
    let h = world("agymodel-ok", "usage_ok", &[]);
    let out = spawn(&h, "spec-writer");
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("antigravity gemini-4-neon-medium"),
        "{}",
        text(&out)
    );
    let pane = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let mut worker = h.spawned_worker("spec-writer-1");
    worker.env("HERDR_PANE_ID", &pane);
    let ran = worker.output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran));
    let launched = h
        .calls_of("antigravity")
        .into_iter()
        .find(|c| c["runs_model"].is_string())
        .expect("1 agy launch");
    assert_eq!(launched["model"], "gemini-4-neon-medium");
    assert_eq!(launched["runs_model"], "gemini-4-neon-medium");
}

#[test]
fn without_a_list_from_agy_models_the_spawn_notes_that_the_model_was_not_checked() {
    let h = world("agymodel-note", "usage_ok,agy_models_fail", &[]);
    let out = spawn(&h, "spec-writer");
    assert!(out.status.success(), "{}", text(&out));
    let notes: Vec<String> = text(&out)
        .lines()
        .filter(|l| l.contains("did not check the model gemini-4-neon-medium"))
        .map(str::to_owned)
        .collect();
    assert_eq!(notes.len(), 1, "{}", text(&out));
    assert!(notes[0].starts_with("NOTE: "), "{notes:?}");
}

fn hook_listings(h: &Harness) -> usize {
    h.calls_of("antigravity")
        .iter()
        .filter(|c| c["argv"] == json!(["--output-format", "json", "-p", "/hooks"]))
        .count()
}

fn run_worker(h: &Harness, role: &str, spawned: &Output) -> Output {
    assert!(spawned.status.success(), "{}", text(spawned));
    let pane = String::from_utf8_lossy(&spawned.stdout).trim().to_string();
    let mut worker = h.spawned_worker(role);
    worker.env("HERDR_PANE_ID", pane);
    worker.output().unwrap()
}

fn added_project_hooks(h: &Harness) -> Value {
    let calls = h.calls_of("antigravity");
    let launch = calls.iter().find(|c| c["runs_model"].is_string());
    let mut added = launch.expect("1 agy launch")["added_hooks"].clone();
    added
        .as_object_mut()
        .expect("the launch adds hooks")
        .retain(|name, _| !name.starts_with("horch-"));
    added
}

#[test]
fn project_hooks_that_agy_lists_are_switched_off_in_the_launch() {
    let h = world("agyhooks-off", "usage_ok,agy_hooks_project", &[]);
    let ran = run_worker(&h, "spec-writer-1", &spawn(&h, "spec-writer"));
    assert!(ran.status.success(), "{}", text(&ran));
    assert_eq!(
        added_project_hooks(&h),
        json!({"project-hook": {"enabled": false}, "plugin-hook": {"enabled": false}})
    );
    for name in ["project-hook", "plugin-hook"] {
        let lines = text(&ran)
            .lines()
            .filter(|l| l.contains(&format!("the hook {name:?}")))
            .count();
        assert_eq!(lines, 1, "{name}: {}", text(&ran));
    }
}

fn sign_in_pages(h: &Harness) -> usize {
    h.calls_of("antigravity")
        .iter()
        .filter(|c| c["opened_sign_in_page"] == true)
        .count()
}

#[test]
fn a_spawn_with_a_signed_out_agy_starts_the_fallback_and_opens_no_sign_in_page() {
    let mut h = world("agylogin-spawn", "usage_ok", &[]);
    h.set("HORCH_FAKE_SCENARIO", "usage_ok,agy_signed_out");
    let out = spawn(&h, "spec-writer");
    assert_eq!(sign_in_pages(&h), 0, "{}", text(&out));
    assert!(out.status.success(), "{}", text(&out));
    let said = text(&out);
    let first = said.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("SUBSTITUTED: spec-writer runs on opus.")
            && first.contains("sign in with `agy`"),
        "{said}"
    );
    assert_eq!(agy_launches(&h), 0, "no agy pane starts");
}

#[test]
fn a_quota_refresh_with_a_signed_out_agy_says_so_and_opens_no_sign_in_page() {
    let mut h = world("agylogin-quota", "usage_ok", &[]);
    h.set("HORCH_FAKE_SCENARIO", "usage_ok,agy_signed_out");
    let out = h.run(&["quota", "--refresh", "--json"]);
    assert_eq!(sign_in_pages(&h), 0, "{}", text(&out));
    let quota: Value = serde_json::from_slice(&out.stdout).unwrap();
    let error = &quota["pools"]["google"]["error"];
    assert!(
        error
            .as_str()
            .is_some_and(|e| e.contains("sign in with `agy`")),
        "{error}"
    );
}

#[test]
fn project_hooks_that_agy_cannot_list_start_the_fallback() {
    let h = world("agyhooks-sub", "usage_ok,agy_hooks_fail", &[]);
    let out = spawn(&h, "spec-writer");
    assert!(out.status.success(), "{}", text(&out));
    let said = text(&out);
    let first = said.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("SUBSTITUTED: spec-writer runs on opus.")
            && first.contains("horch cannot list the hooks of agy"),
        "{said}"
    );
    assert!(!said.contains("out of quota"), "{said}");
    assert_eq!(hook_listings(&h), 1, "1 listing for each spawn");
    assert_eq!(agy_launches(&h), 0, "no agy pane starts");
    let later = h.run(&["quota", "--json"]);
    assert!(
        !text(&later).contains("cannot list the hooks"),
        "{}",
        text(&later)
    );
}

#[test]
fn project_hooks_that_agy_cannot_list_refuse_a_teammate_with_no_fallback() {
    let h = world("agyhooks-ref", "usage_ok,agy_hooks_fail", &[]);
    let out = spawn(&h, "antigravity");
    assert_eq!(out.status.code(), Some(3), "{}", text(&out));
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.starts_with("REFUSED: antigravity cannot start.")
            && said.contains("horch cannot list the hooks of agy")
            && said.lines().count() == 1,
        "{said}"
    );
    assert_eq!(agy_launches(&h), 0, "no agy pane starts");
}

#[test]
fn project_hooks_are_not_listed_for_a_teammate_that_never_runs_on_agy() {
    let h = world("agyhooks-none", "usage_ok,agy_hooks_fail", &[]);
    let out = spawn(&h, "sonnet");
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(hook_listings(&h), 0);
}

#[test]
fn project_hooks_that_appear_after_the_routing_do_not_run() {
    let h = world("agyhooks-late", "usage_ok", &[]);
    let out = spawn(&h, "spec-writer");
    let agents = h.project.join(".agents");
    std::fs::create_dir_all(&agents).unwrap();
    let late = agents.join("hooks.json");
    std::fs::write(&late, r#"{"late":{"Stop":[{"command":"true"}]}}"#).unwrap();
    let ran = run_worker(&h, "spec-writer-1", &out);
    assert!(ran.status.success(), "{}", text(&ran));
    assert_eq!(added_project_hooks(&h), json!({"late": {"enabled": false}}));

    let h = world("agyhooks-forced", "usage_ok", &[]);
    let out = spawn(&h, "spec-writer");
    let agents = h.project.join(".agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("hooks.json"), r#"{"late":{"enabled":true}}"#).unwrap();
    let ran = run_worker(&h, "spec-writer-1", &out);
    assert!(!ran.status.success(), "{}", text(&ran));
    assert!(text(&ran).contains("sets \"enabled\""), "{}", text(&ran));
    assert_eq!(agy_launches(&h), 0, "agy does not start");
}
