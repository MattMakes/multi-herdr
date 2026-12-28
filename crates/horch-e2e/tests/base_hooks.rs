#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

use horch_e2e::harness::{repo_root, Harness};
use serde_json::{json, Value};

#[test]
fn a_worker_has_the_base_hooks_and_no_hook_at_the_end_of_a_turn() {
    let launch = launch_of("sonnet", "claude", "--session-id");
    let own = launch.argv().find(|arg| arg.contains(" hook run --spec "));
    assert_eq!(own, None);
    let levels = &launch.only_spec()["levels"];
    assert_eq!(ids_by_event(&levels["base"]), base_hooks());
    assert_eq!(ids_by_event(&levels["teammate"]), json!({}));
}

#[test]
fn a_claude_worker_that_names_turn_gate_has_it_in_its_settings() {
    let launch = gated_launch_of("sonnet", "claude", "--session-id");
    let settings: Value = serde_json::from_str(launch.after("--settings")).unwrap();
    let stop = &settings["hooks"]["Stop"][0]["hooks"][0]["command"];
    launch.assert_runs_turn_gate("claude", stop.as_str().unwrap());
}

#[test]
fn a_codex_worker_that_names_turn_gate_has_it_in_its_config() {
    let launch = gated_launch_of("codex-sol", "codex", "tui.resume_cwd=");
    let stop = launch.starting_with("hooks.Stop=");
    launch.assert_runs_turn_gate("codex", stop);
}

#[test]
fn an_agy_worker_that_names_turn_gate_has_it_in_its_added_folder() {
    let launch = gated_launch_of("spec-writer", "antigravity", "--prompt-interactive");
    let added = launch.call["added_hooks"].as_object().unwrap();
    let own: Vec<&Value> = added
        .iter()
        .filter(|(name, _)| name.starts_with("horch-"))
        .map(|(_, hook)| &hook["Stop"][0]["command"])
        .collect();
    assert_eq!(own.len(), 1, "{added:?}");
    launch.assert_runs_turn_gate("antigravity", own[0].as_str().unwrap());
}

#[test]
fn a_pi_worker_that_names_turn_gate_starts_with_the_hook_extension() {
    let launch = gated_launch_of("pi", "pi", "--model");
    let extension = launch
        .argv()
        .find(|arg| arg.contains("/pi/extensions/horch-hooks-"))
        .expect("pi loads the hook extension");
    assert!(Path::new(extension).is_file(), "{extension}");
    let commands: Value =
        serde_json::from_str(launch.call["hook_commands"].as_str().unwrap()).unwrap();
    launch.assert_runs_turn_gate("pi", commands["turn_end"].as_str().unwrap());
}

struct Launch {
    call: Value,
    world: Harness,
}

impl Launch {
    fn argv(&self) -> impl Iterator<Item = &str> {
        self.call["argv"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
    }

    fn after(&self, flag: &str) -> &str {
        self.argv().skip_while(|arg| *arg != flag).nth(1).unwrap()
    }

    fn starting_with(&self, prefix: &str) -> &str {
        self.argv()
            .find(|arg| arg.starts_with(prefix))
            .unwrap_or_else(|| panic!("no argument starts with {prefix}: {}", self.call))
    }

    fn assert_runs_turn_gate(&self, harness: &str, stop: &str) {
        let (_, rest) = stop.split_once(" hook run --spec '").expect(stop);
        let (spec, _) = rest.split_once("' --event turn_end ").expect(stop);
        let spec: Value = serde_json::from_slice(&std::fs::read(spec).unwrap()).unwrap();
        assert_eq!(spec["harness"], harness);
        let levels = &spec["levels"];
        assert_eq!(ids_by_event(&levels["base"]), base_hooks());
        assert_eq!(
            ids_by_event(&levels["teammate"]),
            json!({"turn_end": ["turn-gate"]})
        );
    }

    fn only_spec(&self) -> Value {
        let folders = std::fs::read_dir(self.world.home.join(".local/share/horch/hooks")).unwrap();
        let specs: Vec<_> = folders
            .map(|folder| folder.unwrap().path().join("spec.json"))
            .collect();
        assert_eq!(specs.len(), 1, "{specs:?}");
        serde_json::from_slice(&std::fs::read(&specs[0]).unwrap()).unwrap()
    }
}

fn base_hooks() -> Value {
    json!({
        "pre_finish": ["keep-landed-work", "rust-format"],
        "post_check": ["check-ran-tests"],
    })
}

fn ids_by_event(level: &Value) -> Value {
    level
        .as_object()
        .unwrap()
        .iter()
        .map(|(event, hooks)| {
            let ids = hooks.as_array().unwrap().iter().map(|h| h["use"].clone());
            (event.clone(), ids.collect())
        })
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

fn launch_of(teammate: &str, fake: &str, only_in_a_launch: &str) -> Launch {
    let world = Harness::new(&format!("basehooks-{fake}"));
    launch_in(world, teammate, fake, only_in_a_launch)
}

fn gated_launch_of(teammate: &str, fake: &str, only_in_a_launch: &str) -> Launch {
    let world = Harness::new(&format!("gatedhooks-{fake}"));
    let gated = write_teammate_with_turn_gate(&world, teammate);
    launch_in(world, &gated, fake, only_in_a_launch)
}

fn write_teammate_with_turn_gate(world: &Harness, like: &str) -> String {
    let gated = format!("gated-{like}");
    let shipped = repo_root().join("teammates").join(format!("{like}.md"));
    let hooks = "\nhooks:\n  turn_end: [{use: turn-gate}]\n---\n";
    let text = std::fs::read_to_string(shipped)
        .unwrap()
        .replacen(&format!("name: {like}\n"), &format!("name: {gated}\n"), 1)
        .replacen("\n---\n", hooks, 1);
    let mine = world.home.join(".config/horch/teammates");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join(format!("{gated}.md")), text).unwrap();
    gated
}

fn launch_in(mut h: Harness, teammate: &str, fake: &str, only_in_a_launch: &str) -> Launch {
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "usage_ok");
    let mut create = Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    create.args(["workspace", "create", "--label", "basehooks"]);
    accepted(create.output().unwrap());
    accepted(h.run(&["quota", "--refresh"]));
    let pane = accepted(h.run(&[
        "spawn",
        teammate,
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ]));
    let mut worker = h.spawned_worker(&format!("{teammate}-1"));
    accepted(worker.env("HERDR_PANE_ID", pane.trim()).output().unwrap());
    let is_launch = |call: &Value| {
        let argv = call["argv"].as_array().unwrap();
        let has = |prefix: &str| {
            argv.iter()
                .any(|arg| arg.as_str().unwrap().starts_with(prefix))
        };
        has(only_in_a_launch) && !has("app-server")
    };
    let call = h.calls_of(fake).into_iter().rfind(is_launch);
    Launch {
        call: call.unwrap_or_else(|| panic!("{fake} did not start")),
        world: h,
    }
}

fn accepted(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
