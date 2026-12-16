use std::path::PathBuf;
use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::{json, Value};

const NOW: &str = "2026-09-28T18:00:00Z";
const PROBED: &str = "\"observed_at\": \"2026-09-28T17:55:00Z\"";
const PROBED_LATER: &str = "\"observed_at\": \"2026-09-28T18:30:00Z\"";

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn quota_file(h: &Harness) -> PathBuf {
    h.root.join("quota.json")
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    std::fs::copy(fixtures().join("quota/all-ok.json"), quota_file(&h)).unwrap();
    h.set("HORCH_NOW", NOW);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h.set("HORCH_QUOTA_FILE", quota_file(&h).to_string_lossy());
    h
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let out = h.run(args);
    assert!(
        out.status.success(),
        "{args:?}\n{}\n{}",
        stdout(&out),
        stderr(&out)
    );
    stdout(&out)
}

fn route(h: &Harness, teammate: &str) -> String {
    ok(h, &["route", teammate])
}

fn spawn(h: &Harness, teammate: &str) -> String {
    ok(h, &["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"])
}

fn quota_json(h: &Harness) -> Value {
    serde_json::from_str(&ok(h, &["quota", "--json"])).unwrap()
}

fn window(json: &Value, pool: &str, name: &str, scope: Option<&str>) -> Value {
    json["pools"][pool]["windows"]
        .as_array()
        .unwrap_or_else(|| panic!("no windows for {pool}: {json:#}"))
        .iter()
        .find(|w| w["name"] == name && w["scope_model"] == json!(scope))
        .cloned()
        .unwrap_or_else(|| panic!("no {pool} {name} window: {json:#}"))
}

fn is_manual(window: &Value) -> bool {
    window["manual"] == true
}

fn history(h: &Harness) -> Vec<Value> {
    let path = h.state.join("telemetry/quota-history-2026-09.jsonl");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}")))
        .collect()
}

fn assert_no_sentinels(h: &Harness) {
    for file in h.state_files() {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        for sentinel in ["SENTINEL", "sentinel@", "acct_"] {
            assert!(!text.contains(sentinel), "{sentinel} in {}", file.display());
        }
    }
}

fn probe_after_the_overrides(h: &Harness) {
    let file = quota_file(h);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(PROBED), "the fixture changed");
    std::fs::write(&file, text.replace(PROBED, PROBED_LATER)).unwrap();
}

#[test]
fn a_forced_state_changes_the_route_and_the_spawn_and_a_clear_restores_them() {
    let h = world("ovr-state");
    assert!(route(&h, "researcher").starts_with("SPAWN:"));

    let set = ok(&h, &["quota", "set", "claude", "--state", "exhausted"]);
    assert!(set.contains("EXHAUSTED(manual)"), "{set}");
    let routed = route(&h, "researcher");
    assert!(routed.starts_with("SUBSTITUTED:"), "{routed}");
    assert!(routed.contains("manual override (exhausted)"), "{routed}");
    assert!(spawn(&h, "researcher").starts_with("SUBSTITUTED: researcher runs on codex-sol."));

    let clear = ok(&h, &["quota", "clear", "claude"]);
    assert!(clear.starts_with("claude: override cleared"), "{clear}");
    assert!(route(&h, "researcher").starts_with("SPAWN:"));
    assert!(!spawn(&h, "researcher").contains("SUBSTITUTED"));
    assert!(!ok(&h, &["quota"]).contains("manual"));
    assert_no_sentinels(&h);
}

#[test]
fn an_until_probe_override_ends_at_the_next_probe_and_a_pinned_one_stays() {
    let h = world("ovr-hold");
    ok(
        &h,
        &["quota", "set", "claude", "--window", "7d", "--used", "95%"],
    );
    ok(
        &h,
        &[
            "quota", "set", "codex", "--window", "7d", "--used", "95%", "--pin",
        ],
    );
    let before = quota_json(&h);
    for pool in ["claude", "codex"] {
        let w = window(&before, pool, "7d", None);
        assert!(is_manual(&w) && w["used"] == 0.95, "{pool}: {w:#}");
    }

    probe_after_the_overrides(&h);
    let after = quota_json(&h);
    let released = window(&after, "claude", "7d", None);
    assert!(
        !is_manual(&released) && released["used"] == 0.4,
        "{released:#}"
    );
    let kept = window(&after, "codex", "7d", None);
    assert!(is_manual(&kept) && kept["used"] == 0.95, "{kept:#}");
}

#[test]
fn a_pinned_override_ends_when_its_reset_time_has_passed() {
    let mut h = world("ovr-resets");
    ok(
        &h,
        &[
            "quota",
            "set",
            "claude",
            "--window",
            "7d",
            "--used",
            "95%",
            "--pin",
            "--resets",
            "2026-09-28T20:00:00Z",
        ],
    );
    assert!(is_manual(&window(&quota_json(&h), "claude", "7d", None)));

    h.set("HORCH_NOW", "2026-09-28T21:00:00Z");
    let expired = window(&quota_json(&h), "claude", "7d", None);
    assert!(
        !is_manual(&expired) && expired["used"] == 0.4,
        "{expired:#}"
    );
}

#[test]
fn a_window_override_creates_the_window_of_a_pool_without_a_probe() {
    let h = world("ovr-zen");
    let set = ok(
        &h,
        &[
            "quota",
            "set",
            "opencode-zen",
            "--window",
            "5h",
            "--used",
            "80%",
        ],
    );
    assert!(set.contains("80%(manual)"), "{set}");
    let created = window(&quota_json(&h), "opencode-zen", "5h", None);
    assert!(is_manual(&created), "{created:#}");
    assert_eq!(
        (&created["used"], &created["minutes"]),
        (&json!(0.8), &json!(300))
    );
    assert!(created["probe_used"].is_null(), "{created:#}");
    assert!(ok(&h, &["quota"]).contains("80%(manual)"));
}

#[test]
fn each_set_and_clear_adds_one_manual_history_line() {
    let h = world("ovr-history");
    let steps: [(&[&str], &str); 4] = [
        (&["set", "claude", "--window", "7d", "--used", "85%"], "set"),
        (&["set", "claude", "--state", "tight"], "force_state"),
        (&["clear", "claude", "--window", "7d"], "clear"),
        (&["clear", "claude", "--state"], "clear"),
    ];
    for (n, (args, action)) in steps.iter().enumerate() {
        let mut argv = vec!["quota"];
        argv.extend_from_slice(args);
        ok(&h, &argv);
        let lines = history(&h);
        assert_eq!(lines.len(), n + 1, "{argv:?}: {lines:#?}");
        let last = &lines[n];
        assert_eq!(
            (&last["source"], &last["action"]),
            (&json!("manual"), &json!(action))
        );
        assert_eq!(last["pool"], "claude", "{last:#}");
    }
    let windows: Vec<Value> = history(&h).iter().map(|l| l["window"].clone()).collect();
    assert_eq!(
        windows,
        [json!("7d"), Value::Null, json!("7d"), Value::Null]
    );
    assert_no_sentinels(&h);
}

#[test]
fn an_override_never_changes_the_measured_quota_file() {
    let h = world("ovr-measured");
    let measured = std::fs::read(quota_file(&h)).unwrap();
    ok(
        &h,
        &["quota", "set", "claude", "--state", "exhausted", "--pin"],
    );
    ok(
        &h,
        &["quota", "set", "codex", "--window", "7d", "--used", "50%"],
    );
    assert_eq!(std::fs::read(quota_file(&h)).unwrap(), measured);
}
