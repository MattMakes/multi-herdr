use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Output, Stdio};

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

const MONTH_FILE: &str = "invocations-2026-09.jsonl";

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn world(name: &str, fixture: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures()
            .join("quota")
            .join(format!("{fixture}.json"))
            .to_string_lossy(),
    );
    h
}

fn month_file(h: &Harness) -> PathBuf {
    h.state.join("telemetry").join(MONTH_FILE)
}

fn rows(h: &Harness) -> Vec<Value> {
    std::fs::read_to_string(month_file(h))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}")))
        .collect()
}

fn only_row(h: &Harness) -> Value {
    let mut all = rows(h);
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}

fn spawn_argv<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut argv = vec!["spawn"];
    argv.extend_from_slice(args);
    argv.extend_from_slice(&["--from-pane", "w1:p1", "--no-tile"]);
    argv
}

fn spawn(h: &Harness, args: &[&str]) -> Output {
    h.run(&spawn_argv(args))
}

fn spawn_ok(h: &Harness, args: &[&str]) -> Output {
    let out = spawn(h, args);
    assert!(
        out.status.success(),
        "{args:?}\n{}\n{}",
        stdout(&out),
        stderr(&out)
    );
    out
}

fn fleet(h: &Harness) -> Output {
    let cwd = h.project.to_string_lossy().into_owned();
    h.run(&["fleet", "opus", "--no-update", "--cwd", &cwd])
}

#[test]
fn a_plain_spawn_writes_one_spawned_line() {
    let h = world("inv-spawned", "all-ok");
    spawn_ok(&h, &["opus"]);
    let row = only_row(&h);
    assert_eq!(row["outcome"], "spawned", "{row:#}");
    assert_eq!(row["requested"], "opus");
    assert_eq!(row["ran_as"], "opus");
    assert_eq!(row["agent"], "claude");
    assert_eq!(row["pool"], "claude");
    assert_eq!(row["pool_state"], "ok");
    assert_eq!(row["ran_pool"], "claude");
    assert_eq!(row["mode"], "fresh");
    assert_eq!(row["by"], "operator");
    assert_eq!(row["ts"], "2026-09-28T18:00:00Z");
    assert!(row["record_id"].is_string(), "{row:#}");
    assert!(row["launch_ms"].is_u64(), "{row:#}");
    assert_eq!(row["flags"], serde_json::json!([]));
}

#[test]
fn a_substitution_writes_one_substituted_line_with_both_pools() {
    let h = world("inv-subst", "claude-exhausted-codex-ok");
    let out = spawn_ok(&h, &["researcher"]);
    assert!(stdout(&out).starts_with("SUBSTITUTED: researcher runs on codex-sol."));
    let row = only_row(&h);
    assert_eq!(row["outcome"], "substituted", "{row:#}");
    assert_eq!(row["requested"], "researcher");
    assert_eq!(row["ran_as"], "codex-sol");
    assert_eq!(row["pool"], "claude");
    assert_eq!(row["pool_state"], "exhausted");
    assert_eq!(row["ran_pool"], "codex");
    assert_eq!(row["agent"], "codex");
    assert!(
        row["reason"].as_str().unwrap().starts_with("claude "),
        "{row:#}"
    );
}

#[test]
fn a_gate_refusal_writes_one_refused_line_and_no_record() {
    let h = world("inv-refused", "all-exhausted");
    let out = spawn(&h, &["researcher"]);
    assert!(!out.status.success(), "{}", stdout(&out));
    let row = only_row(&h);
    assert_eq!(row["outcome"], "refused", "{row:#}");
    assert_eq!(row["requested"], "researcher");
    assert!(
        row["ran_as"].is_null() && row["ran_pool"].is_null(),
        "{row:#}"
    );
    assert!(
        row["record_id"].is_null() && row["role"].is_null(),
        "{row:#}"
    );
    assert!(
        row["reason"].as_str().unwrap().contains("REFUSED"),
        "{row:#}"
    );
}

#[test]
fn a_failed_pane_split_writes_one_launch_failed_line() {
    let mut h = world("inv-failed", "all-ok");
    h.set("HORCH_FAULT", "delivery-probe-ms:100,fail-pane-split");
    let out = spawn(&h, &["opus"]);
    assert!(!out.status.success(), "{}", stdout(&out));
    let row = only_row(&h);
    assert_eq!(row["outcome"], "launch_failed", "{row:#}");
    assert_eq!(row["requested"], "opus");
    assert!(row["ran_pool"].is_null(), "{row:#}");
    assert!(
        row["reason"].as_str().unwrap().contains("fail-pane-split"),
        "{row:#}"
    );
}

#[test]
fn horch_fleet_writes_the_orchestrator_line() {
    let mut h = world("inv-fleet", "all-ok");
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set("HORCH_NO_WAKE", "1").set("HORCH_NO_WATCHDOG", "1");
    let out = fleet(&h);
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    let row = only_row(&h);
    assert_eq!(row["outcome"], "spawned", "{row:#}");
    assert!(
        row["requested"]
            .as_str()
            .unwrap()
            .starts_with("orchestrator"),
        "{row:#}"
    );
    assert_eq!(row["mode"], "fresh");
    assert_eq!(row["by"], "operator");
    assert!(row["record_id"].is_string(), "{row:#}");
}

fn create_workspace(h: &Harness) {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    let out = cmd
        .args(["workspace", "create", "--label", "inv"])
        .output()
        .expect("creating the fake workspace");
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn a_spawn_from_a_seated_caller_is_attributed_to_the_orchestrator() {
    let h = world("inv-by-orch", "all-ok");
    create_workspace(&h);
    let first = spawn_ok(&h, &["sonnet"]);
    let pane = stdout(&first).lines().last().unwrap().trim().to_string();
    let seated = h
        .horch(&["worker", "sonnet-1"])
        .env("HERDR_PANE_ID", &pane)
        .output()
        .expect("running horch worker");
    assert!(
        seated.status.success(),
        "{}{}",
        stdout(&seated),
        stderr(&seated)
    );
    let mut cmd = h.horch(&["spawn", "opus", "--no-tile"]);
    let out = cmd
        .env("HERDR_PANE_ID", &pane)
        .output()
        .expect("running horch spawn");
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    let by: Vec<Value> = rows(&h).iter().map(|r| r["by"].clone()).collect();
    assert_eq!(by, ["operator", "orchestrator"], "{:#?}", rows(&h));
}

#[test]
fn a_spawn_with_the_horch_tag_is_attributed_to_horch() {
    let mut h = world("inv-by-horch", "all-ok");
    h.set("HORCH_INVOKED_BY", "horch");
    spawn_ok(&h, &["opus"]);
    assert_eq!(only_row(&h)["by"], "horch");
}

#[test]
fn a_spawn_with_the_respawn_tag_is_attributed_to_respawn() {
    let mut h = world("inv-by-respawn", "all-ok");
    h.set("HORCH_INVOKED_BY", "respawn");
    spawn_ok(&h, &["opus"]);
    let row = only_row(&h);
    assert_eq!(row["by"], "respawn", "{row:#}");
    assert_eq!(row["outcome"], "spawned", "{row:#}");
}

#[test]
fn two_spawns_at_the_same_time_write_two_valid_lines() {
    let h = world("inv-parallel", "all-ok");
    let spawn_child = |role: &str| {
        let mut cmd = h.horch(&spawn_argv(&["opus", "--role", role]));
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.spawn().expect("starting horch spawn")
    };
    let children = [spawn_child("opus-a"), spawn_child("opus-b")];
    for child in children {
        let out = child.wait_with_output().expect("waiting for horch spawn");
        assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    }
    let all = rows(&h);
    assert_eq!(all.len(), 2, "{all:#?}");
    let ids: BTreeSet<&str> = all
        .iter()
        .map(|r| r["invocation_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "{all:#?}");
    assert!(all.iter().all(|r| r["outcome"] == "spawned"), "{all:#?}");
}

#[cfg(unix)]
#[test]
fn a_read_only_month_file_warns_and_the_spawn_still_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let h = world("inv-readonly", "all-ok");
    let file = month_file(&h);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = spawn_ok(&h, &["opus"]);
    assert!(
        stderr(&out).contains("horch: warning: could not record invocation:"),
        "{}",
        stderr(&out)
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
}

#[test]
fn the_state_folder_holds_no_task_text_after_a_refused_spawn() {
    let h = world("inv-sentinel", "all-ok");
    let out = spawn(
        &h,
        &[
            "opus",
            "SENTINEL-CONTENT sentinel@example.invalid acct_SENTINEL",
        ],
    );
    assert!(!out.status.success(), "{}", stdout(&out));
    assert_eq!(only_row(&h)["outcome"], "refused");
    for file in h.state_files() {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        for sentinel in ["SENTINEL", "sentinel@", "acct_"] {
            assert!(!text.contains(sentinel), "{sentinel} in {}", file.display());
        }
    }
}
