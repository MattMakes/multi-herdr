use std::path::PathBuf;

use horch_e2e::harness::{self, Harness};
use serde_json::Value;

#[cfg(unix)]
use crate::e2e::CollectorGuard;
use crate::e2e::{corpus, stderr, stdout, NOW};

#[cfg(unix)]
pub(crate) fn wait_started(h: &Harness) {
    let start = h.state.join("telemetry/start.json");
    let info = h.state.join("telemetry/collector.json");
    harness::wait_for_or(
        "the started collector to hold the lock",
        || {
            let record: Value = serde_json::from_str(&std::fs::read_to_string(&info).ok()?).ok()?;
            let pid = u32::try_from(record["pid"].as_u64()?).ok()?;
            let live = horch_core::procid::alive(pid, record["pid_start"].as_u64());
            (live && !start.exists()).then_some(())
        },
        || {
            format!(
                "start.json: {:?}\nstarting.json: {:?}",
                std::fs::read_to_string(&start).ok(),
                std::fs::read_to_string(h.state.join("telemetry/starting.json")).ok()
            )
        },
    );
}

fn hold_lock(h: &Harness) {
    let identity = horch_core::exeid::exe_identity(&Harness::horch_bin())
        .expect("the horch binary under test has an identity");
    let mut record = serde_json::json!({
        "pid": std::process::id(),
        "started_at": NOW,
        "host": "test",
        "exe": {
            "path": identity.path,
            "len": identity.len,
            "mtime_ns": identity.mtime_ns,
        },
    });
    if let Some(start) = horch_core::procid::start_time(std::process::id()) {
        record["pid_start"] = start.into();
    }
    write_lock(h, &record.to_string());
}

fn hold_old_lock(h: &Harness) {
    write_lock(
        h,
        &format!(
            r#"{{"pid":{},"started_at":"{NOW}","host":"test"}}"#,
            std::process::id()
        ),
    );
}

fn write_lock(h: &Harness, record: &str) {
    std::fs::create_dir_all(h.state.join("telemetry/collector.lock")).unwrap();
    std::fs::write(h.state.join("telemetry/collector.json"), record).unwrap();
}

#[cfg(unix)]
#[test]
fn spc_02_a_held_lock_prints_the_live_collector_and_exits_0() {
    let h = corpus("spc02");
    hold_lock(&h);
    let out = h.run(&["telemetry"]);
    assert_eq!(out.status.code(), Some(0));
    let pid = std::process::id();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("telemetry collector is live (pid {pid}): http server unavailable\n")
    );
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/collector.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        info["pid"].as_u64(),
        Some(u64::from(pid)),
        "the second horch telemetry took no lock"
    );
    let served = serde_json::json!({
        "schema": 1, "url": "http://127.0.0.1:4690/", "host": "127.0.0.1", "port": 4690,
        "pid": info["pid"], "pid_start": info["pid_start"], "token": "t",
        "started_at": NOW,
    });
    std::fs::write(h.state.join("telemetry/server.json"), served.to_string()).unwrap();
    let out = h.run(&["telemetry"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("telemetry collector is live (pid {pid}): http://127.0.0.1:4690/\n")
    );
    assert_eq!(
        h.run(&["telemetry", "collect", "--once"]).status.code(),
        Some(2)
    );
}

#[cfg(unix)]
#[test]
fn spc_03_ensure_argv() {
    let mut h = corpus("spc03");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    let _guard = CollectorGuard(h.state.clone());
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    wait_started(&h);
    let calls: Vec<Vec<String>> = h
        .calls_of("herdr")
        .into_iter()
        .map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).unwrap())
        .filter(|a| a[..2] != ["workspace", "list"])
        .collect();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(
        calls[0][..4],
        ["workspace", "create", "--label", "horch telemetry"]
    );
    assert!(calls[0].contains(&"--no-focus".to_string()), "{calls:?}");
    assert_eq!(calls[1][..2], ["pane", "run"]);
    assert!(h.violations().is_empty(), "{:?}", h.violations());
}

#[test]
fn spc_03_ensure_noop_when_live() {
    let h = corpus("spc03b");
    hold_lock(&h);
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success());
    assert!(
        stdout(&out).contains("telemetry collector is live"),
        "{}",
        stdout(&out)
    );
    assert!(h.calls_of("herdr").is_empty(), "no herdr call at all");
}

#[test]
fn spc_03_ensure_warns_and_succeeds_for_a_collector_it_cannot_stop() {
    let h = corpus("spc03c");
    hold_old_lock(&h);
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    assert!(
        stdout(&out).contains("telemetry collector is live"),
        "{}",
        stdout(&out)
    );
    let pid = std::process::id().to_string();
    let err = stderr(&out);
    assert_eq!(err.matches("did not stop it").count(), 1, "{err}");
    assert!(err.contains(&format!("pid {pid}")), "{err}");
    assert!(
        err.contains(&format!("`ps -p {pid} -o command=`")),
        "the hint names the check: {err}"
    );
    assert!(err.contains("runs `horch telemetry collect`"), "{err}");
    assert!(h.calls_of("herdr").is_empty(), "no herdr call at all");
}

fn workspaces_of(h: &Harness) -> Vec<(String, String)> {
    let mut path = h.log.clone().into_os_string();
    path.push(".state.json");
    let state: Value =
        serde_json::from_str(&std::fs::read_to_string(PathBuf::from(path)).unwrap()).unwrap();
    state["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["workspace_id"].as_str().unwrap().to_string(),
                w["label"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[cfg(unix)]
fn hold_dead_lock(h: &Harness, pane: &str) {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    write_lock(
        h,
        &serde_json::json!({
            "pid": pid, "started_at": NOW, "host": "test", "pane_id": pane,
            "pid_start": 1u64,
        })
        .to_string(),
    );
}

fn herdr_violations(h: &Harness) -> Vec<String> {
    let mut all = h.violations();
    all.dedup();
    all
}

#[cfg(unix)]
#[test]
fn spc_03_restart_after_a_dead_collector_leaves_1_telemetry_workspace() {
    let mut h = corpus("spc03d");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    h.seed_workspaces(&[
        ("w1", "multi-herdr", 1),
        ("w2", "horch telemetry", 1),
        ("w3", "horch telemetry", 1),
    ]);
    hold_dead_lock(&h, "w2:p1");
    let _guard = CollectorGuard(h.state.clone());
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    wait_started(&h);
    assert_eq!(
        workspaces_of(&h),
        [
            ("w1".to_string(), "multi-herdr".to_string()),
            ("w2".to_string(), "horch telemetry".to_string()),
        ]
    );
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/collector.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(info["pane_id"], "w2:p1", "the old workspace is reused");
    assert_eq!(
        herdr_violations(&h),
        ["herdr: mutating call: herdr workspace close w3"]
    );
}

#[cfg(unix)]
#[test]
fn spc_03_restart_closes_an_old_workspace_it_cannot_reuse() {
    let mut h = corpus("spc03e");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    h.seed_workspaces(&[("w1", "horch telemetry", 2), ("w2", "telemetry", 1)]);
    let _guard = CollectorGuard(h.state.clone());
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    wait_started(&h);
    assert_eq!(
        workspaces_of(&h),
        [
            ("w2".to_string(), "telemetry".to_string()),
            ("w3".to_string(), "horch telemetry".to_string()),
        ]
    );
    assert_eq!(
        herdr_violations(&h),
        ["herdr: mutating call: herdr workspace close w1"]
    );
}

#[test]
fn spc_03_a_live_collector_keeps_every_workspace() {
    let h = corpus("spc03f");
    h.seed_workspaces(&[("w1", "horch telemetry", 1), ("w2", "horch telemetry", 1)]);
    hold_lock(&h);
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    assert_eq!(workspaces_of(&h).len(), 2);
    assert!(h.calls_of("herdr").is_empty(), "no herdr call at all");
}

#[test]
fn spc_06_fleet_survives_ensure_failure() {
    let mut h = Harness::new("spc06");
    h.set("HORCH_FAKE_FAIL_LABEL", "horch telemetry");
    let project = h.project.to_string_lossy().into_owned();
    let out = h.run(&["fleet", "--cwd", &project]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    let warnings: Vec<&str> = stdout(&out)
        .lines()
        .filter(|l| l.starts_with("warning: telemetry"))
        .map(|_| "w")
        .collect();
    assert_eq!(warnings.len(), 1, "{}", stdout(&out));
}
