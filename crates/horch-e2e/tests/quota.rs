use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

#[cfg(unix)]
use crate::e2e::CollectorGuard;
use crate::e2e::{corpus, json, sorted_keys, stderr, stdout, NOW};
#[cfg(unix)]
use crate::telemetry_collector::wait_started;

fn warm_quota_fakes(h: &Harness) {
    for fake in ["claude", "codex", "pi", "ollama"] {
        assert!(std::process::Command::new(h.bin.join(fake))
            .arg("warm")
            .status()
            .unwrap()
            .success());
    }
}

pub(crate) fn quota_fixture(name: &str) -> String {
    fixtures()
        .join("quota")
        .join(format!("{name}.json"))
        .to_string_lossy()
        .into_owned()
}

fn probes_of(h: &Harness, fake: &str, marker: &str) -> Vec<Value> {
    h.calls_of(fake)
        .into_iter()
        .filter(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == marker))
        })
        .collect()
}

#[test]
fn quo_01_claude_probe_protocol() {
    let mut h = corpus("quo01");
    h.set("HORCH_FAKE_SCENARIO", "usage_exhausted");
    h.set("ANTHROPIC_API_KEY", "dummy");
    warm_quota_fakes(&h);
    let out = h.run(&["quota", "--refresh", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let probes = probes_of(&h, "claude", "stream-json");
    assert_eq!(probes.len(), 1, "one probe process");
    let p = &probes[0];
    let stdin = p["stdin"].as_array().unwrap();
    assert_eq!(stdin.len(), 1, "exactly one stdin line: {stdin:?}");
    let line: Value = serde_json::from_str(stdin[0].as_str().unwrap()).unwrap();
    assert_eq!(line["type"], "control_request");
    assert_eq!(line["request"]["subtype"], "get_usage");
    assert!(
        p["violations"].as_array().unwrap().is_empty(),
        "{:?}",
        p["violations"]
    );
    assert!(!p["env_keys"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "ANTHROPIC_API_KEY"));
    let argv: Vec<String> = serde_json::from_value(p["argv"].clone()).unwrap();
    assert!(
        argv.windows(2)
            .any(|w| w[0] == "--model" && w[1] == "haiku"),
        "{argv:?}"
    );
    let q = json(&out);
    assert_eq!(q["pools"]["claude"]["state"], "exhausted");
    let seven = q["pools"]["claude"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["name"] == "7d" && w["scope_model"].is_null())
        .unwrap();
    assert_eq!(seven["used"].as_f64(), Some(1.0));
    assert_eq!(seven["resets_at"], "2026-10-02T13:59:59Z");
}

#[test]
fn quo_02_codex_probe_protocol() {
    let mut h = corpus("quo02");
    h.set("HORCH_FAKE_SCENARIO", "limits_5h_weekly");
    warm_quota_fakes(&h);
    let out = h.run(&["quota", "--refresh", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let probes = probes_of(&h, "codex", "app-server");
    assert_eq!(probes.len(), 1);
    let methods: Vec<String> = probes[0]["stdin"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            serde_json::from_str::<Value>(l.as_str().unwrap()).unwrap()["method"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert_eq!(
        methods,
        ["initialize", "initialized", "account/rateLimits/read"]
    );
    assert!(probes[0]["violations"].as_array().unwrap().is_empty());
    let q = json(&out);
    let names: Vec<&str> = q["pools"]["codex"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["5h", "7d"]);
}

#[test]
fn quo_google_probe_reads_agy_usage() {
    let mut h = corpus("quogoogle");
    h.set("HORCH_FAKE_SCENARIO", "agy_argon_exhausted");
    h.set("GEMINI_API_KEY", "dummy");
    warm_quota_fakes(&h);
    assert!(std::process::Command::new(h.bin.join("agy"))
        .arg("--version")
        .status()
        .unwrap()
        .success());
    let out = h.run(&["quota", "--refresh", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let probes = probes_of(&h, "antigravity", "/usage");
    assert_eq!(probes.len(), 1, "one probe process");
    let argv: Vec<String> = serde_json::from_value(probes[0]["argv"].clone()).unwrap();
    assert_eq!(argv[..4], ["-p", "/usage", "--output-format", "json"]);
    assert!(
        !argv
            .iter()
            .any(|a| a == "--prompt-interactive" || a == "--model"),
        "{argv:?}"
    );
    assert!(!probes[0]["env_keys"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "GEMINI_API_KEY"));
    let q = json(&out);
    let argon = q["pools"]["google"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["scope_model"] == "argon")
        .unwrap()
        .clone();
    assert_eq!(argon["used"].as_f64(), Some(1.0));
    assert_eq!(q["pools"]["google"]["source"], "usage");

    let route = h.run(&["route", "spec-writer"]);
    let text = format!("{}{}", stdout(&route), stderr(&route));
    assert!(
        text.contains("SPAWN: spec-writer runs as itself on antigravity gemini-4-neon-medium.")
            && text.contains(":gemini "),
        "{text}"
    );
    let route = h.run(&["route", "antigravity"]);
    assert!(
        stdout(&route).contains("SPAWN: antigravity runs as itself"),
        "{}",
        stdout(&route)
    );
}

#[test]
fn quo_03_fallback_on_probe_failure() {
    for scenario in ["hang", "error"] {
        let mut h = corpus(&format!("quo03-{scenario}"));
        h.set("HORCH_FAKE_SCENARIO", scenario);
        disable_google_probe(&mut h);
        if scenario == "hang" {
            h.set("HORCH_PROBE_TIMEOUT_MS", "1500");
        }
        let out = h.run(&["quota", "--refresh", "--json"]);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        let q = json(&out);
        let codex = &q["pools"]["codex"];
        assert_eq!(codex["source"], "rollout", "{scenario}: {codex}");
        assert!(
            codex["error"].as_str().is_some_and(|e| !e.is_empty()),
            "{codex}"
        );
        assert!(!codex["windows"].as_array().unwrap().is_empty());
        assert_ne!(
            q["pools"]["claude"]["state"], "ok",
            "a failed probe never reads ok"
        );
        let plain = h.run(&["quota"]);
        assert!(plain.status.success(), "{}", stderr(&plain));
        let text = stdout(&plain);
        assert!(text.contains("codex: from a rollout written"), "{text}");
        assert!(text.contains("min old"), "{text}");
    }
}

fn disable_google_probe(h: &mut Harness) {
    h.set(
        "HORCH_ANTIGRAVITY_BIN",
        h.bin.join("absent-agy").to_string_lossy().into_owned(),
    );
}

fn failing_quota_refresh(name: &str) -> Harness {
    let mut h = corpus(name);
    disable_google_probe(&mut h);
    warm_quota_fakes(&h);
    h.set("HORCH_FAKE_SCENARIO", "usage_ok");
    let seed = h.run(&["quota", "--refresh"]);
    assert!(seed.status.success(), "{}", stderr(&seed));
    h.set("HORCH_FAKE_SCENARIO", "error");
    h.set("HORCH_NOW", "2026-09-28T18:10:00Z");
    h
}

fn assert_failed_quota_refresh(out: &Output) {
    let text = stdout(out);
    assert_eq!(out.status.code(), Some(1), "{text}\n{}", stderr(out));
    assert!(text.lines().any(contains_claude_windows), "{text}");
    assert!(text.contains("claude: last reading 10 min old"), "{text}");
    assert!(text.contains("claude: get_usage"), "{text}");
}

fn contains_claude_windows(line: &str) -> bool {
    line.starts_with("claude") && line.contains("12%") && line.contains("40%")
}

#[test]
fn quota_refresh_direct_failure_shows_previous_windows() {
    let h = failing_quota_refresh("quota-direct-failure");
    assert_failed_quota_refresh(&h.run(&["quota", "--refresh"]));
}

#[cfg(unix)]
#[test]
fn quota_refresh_collector_failure_shows_previous_windows() {
    let h = failing_quota_refresh("quota-collector-failure");
    let _guard = CollectorGuard(h.state.clone());
    let mut collector = h
        .horch(&["telemetry"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_started(&h);
    let out = h.run(&["quota", "--refresh"]);
    collector.kill().unwrap();
    collector.wait().unwrap();
    assert_failed_quota_refresh(&out);
}

#[test]
fn quota_refresh_succeeds_with_one_new_reading_and_reports_errors() {
    let mut h = failing_quota_refresh("quota-partial");
    h.set("HORCH_FAKE_SCENARIO", "usage_garbage");
    let out = h.run(&["quota", "--refresh"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("claude: get_usage reply has no rate_limits"),
        "{text}"
    );
    assert!(text.contains("claude: last reading 10 min old"), "{text}");
}

#[test]
fn quota_refresh_uses_quota_file_without_probing() {
    let mut h = Harness::new("quota-override");
    h.set("HORCH_NOW", NOW);
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-exhausted"));
    let out = h.run(&["quota", "--refresh", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["pools"]["claude"]["state"], "exhausted");
    assert!(h.calls().is_empty());
}

#[test]
fn quo_06_local_broken() {
    for (scenario, why) in [
        ("crash", "pi --version exited 1"),
        ("model_missing", "not in ollama list"),
    ] {
        let mut h = corpus(&format!("quo06-{scenario}"));
        h.set("HORCH_FAKE_SCENARIO", scenario);
        warm_quota_fakes(&h);
        assert!(h.run(&["quota", "--refresh"]).status.success());
        let out = h.run(&["route", "pi", "--json"]);
        let r = json(&out);
        let local = r["pools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["pool"] == "local")
            .unwrap();
        assert_eq!(local["state"], "broken", "{scenario}: {r}");
        assert!(
            local["detail"].as_str().unwrap().contains(why),
            "{scenario}: {r}"
        );
        assert_eq!(
            out.status.code(),
            Some(3),
            "pi has no fallback, so it is refused"
        );
    }
}

#[test]
fn quota_probe_records_a_crashing_harness() {
    let mut h = corpus("quota-harness-broken");
    h.set("HORCH_FAKE_SCENARIO", "crash");
    warm_quota_fakes(&h);
    let q = json(&h.run(&["quota", "--refresh", "--json"]));
    let why = "pi --version exited 1: pi: Node.js 22.19 or newer is required";
    assert_eq!(q["harnesses"]["pi"]["error"], why, "{q}");
    assert_eq!(q["harnesses"]["claude"]["error"], Value::Null, "{q}");
    assert!(q["harnesses"]["claude"]["version"].is_string(), "{q}");
}

#[test]
fn quo_07_probe_cadence() {
    let mut h = corpus("quo07b");
    let count = |h: &Harness| probes_of(h, "claude", "stream-json").len();
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    warm_quota_fakes(&h);
    h.run(&["quota", "--refresh"]);
    assert_eq!(count(&h), 1);
    h.set("HORCH_NOW", "2026-09-28T18:05:00Z");
    h.run(&["quota", "--refresh"]);
    assert_eq!(count(&h), 2, "--refresh ignores the reading age");
    h.set("HORCH_NOW", "2026-09-28T19:00:00Z");
    h.run(&["quota"]);
    assert_eq!(count(&h), 2, "plain `horch quota` never probes");
}

#[test]
fn spc_05_quota_json_schema() {
    let mut h = corpus("spc05q");
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-exhausted"));
    let q = json(&h.run(&["quota", "--json"]));
    assert_eq!(
        sorted_keys(&q),
        ["pi_models", "pools", "schema", "written_at"]
    );
    assert_eq!(q["pi_models"], serde_json::json!({ "": "local" }));
    assert_eq!(q["schema"], 1);
    assert_eq!(q["written_at"], "2026-09-28T17:55:00Z");
    assert_eq!(
        sorted_keys(&q["pools"]),
        ["claude", "codex", "local", "opencode-zen"]
    );
    assert_exhausted_providers(&q["pools"]);
    assert_probe_free_pools(&q["pools"]);
}

fn assert_exhausted_providers(pools: &Value) {
    assert_eq!(
        without_reason(&pools["claude"], "100%"),
        serde_json::json!({
            "state": "exhausted",
            "observed_at": "2026-09-28T17:55:00Z",
            "source": "get_usage",
            "harness_version": "2.1.284",
            "windows": [
                {
                    "name": "5h",
                    "minutes": 300,
                    "scope_model": null,
                    "used": 0.03,
                    "resets_at": "2026-09-28T19:19:59Z",
                },
                {
                    "name": "7d",
                    "minutes": 10080,
                    "scope_model": null,
                    "used": 1.0,
                    "resets_at": "2026-10-02T13:59:59Z",
                },
                {
                    "name": "7d",
                    "minutes": 10080,
                    "scope_model": "fable",
                    "used": 0.03,
                    "resets_at": "2026-10-02T13:59:59Z",
                },
            ],
            "refusal_seen_at": null,
            "error": null,
        })
    );
    assert_eq!(
        without_reason(&pools["codex"], "99%"),
        serde_json::json!({
            "state": "exhausted",
            "observed_at": "2026-09-28T17:55:00Z",
            "source": "app-server",
            "harness_version": "0.158.0",
            "windows": [
                {
                    "name": "7d",
                    "minutes": 10080,
                    "scope_model": null,
                    "used": 0.99,
                    "resets_at": "2026-10-03T19:15:49Z",
                },
            ],
            "refusal_seen_at": null,
            "error": null,
            "ordinary_usage_allowed": true,
        })
    );
}

fn without_reason(pool: &Value, used: &str) -> Value {
    let mut pool = pool.clone();
    let reason = pool.as_object_mut().unwrap().remove("reason");
    let reason = reason.as_ref().and_then(Value::as_str).unwrap_or_default();
    assert!(
        reason.starts_with("7d ") && reason.contains(used) && reason.ends_with("(>= 0.98)"),
        "the reason names the window, its use and the limit: {reason:?}"
    );
    pool
}

fn assert_probe_free_pools(pools: &Value) {
    let zen = &pools["opencode-zen"];
    assert_eq!(zen["state"], "ok");
    assert_eq!(zen["no_signal"], true);
    let local = &pools["local"];
    assert_eq!(local["state"], "broken");
    assert_eq!(local["error"], "pi --version exited 1");
    for pool in [zen, local] {
        assert_eq!(pool["observed_at"], "2026-09-28T17:55:00Z", "{pool}");
        assert_eq!(pool["windows"], serde_json::json!([]), "{pool}");
    }
}
