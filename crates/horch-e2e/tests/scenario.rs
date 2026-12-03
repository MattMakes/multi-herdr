use std::collections::HashSet;
use std::path::{Path, PathBuf};

use horch_e2e::harness::{copy_tree, fixtures, wait_for, Harness};
use serde_json::Value;

fn pass(step: &str) {
    println!("PASS {step}");
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn copy_half(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            copy_half(&e.path(), &to.join(e.file_name()));
        }
        return;
    }
    let text = std::fs::read_to_string(from).unwrap();
    let text = if from.extension().and_then(|e| e.to_str()) == Some("jsonl") {
        let lines: Vec<&str> = text.lines().collect();
        lines[..lines.len() / 2]
            .iter()
            .map(|l| format!("{l}\n"))
            .collect()
    } else {
        text
    };
    std::fs::write(to, text).unwrap();
}

fn events(h: &Harness) -> Vec<Value> {
    let dir = h.state.join("telemetry");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with("events-") {
            for line in std::fs::read_to_string(e.path()).unwrap().lines() {
                out.push(serde_json::from_str(line).unwrap());
            }
        }
    }
    out
}

fn total(events: &[Value]) -> f64 {
    events
        .iter()
        .map(|e| e["cost_usd"].as_f64().unwrap_or(0.0))
        .sum()
}

fn no_duplicate_keys(events: &[Value]) {
    let mut keys = HashSet::new();
    for e in events {
        let k = (
            e["agent"].to_string(),
            e["session_id"].to_string(),
            e["event_id"].to_string(),
        );
        assert!(keys.insert(k.clone()), "duplicate event key {k:?}");
    }
}

fn week_cost(snapshot: &Value) -> f64 {
    snapshot["rollups"]["7d"]["by_kind"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["cost_usd"].as_f64().unwrap())
        .sum()
}

fn http_get(port: u16, path: &str) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, head.to_string(), body.to_string())
}

fn served_port(h: &Harness) -> u16 {
    let file = h.state.join("telemetry/server.json");
    let info: Value = wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    });
    u16::try_from(info["port"].as_u64().unwrap()).unwrap()
}

fn ticked_snapshot(port: u16) -> Value {
    wait_for("a snapshot after 1 tick", || {
        let (status, _, body) = http_get(port, "/api/snapshot");
        let body: Value = serde_json::from_str(&body).ok()?;
        (status == 200 && body["server"]["tick_count"].as_u64()? >= 1).then_some(body)
    })
}

fn stop(child: &mut std::process::Child) {
    let pid = child.id();
    if let Some(started) = horch_core::procid::start_time(pid) {
        horch_core::procid::signal_same(pid, started, libc::SIGTERM);
    }
    let _ = child.wait();
}

fn serve_and_check(h: &Harness) {
    let on_disk: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/snapshot.json")).unwrap(),
    )
    .unwrap();
    let mut child = h
        .horch(&["telemetry"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let port = served_port(h);
    let (status, head, body) = http_get(port, "/");
    assert_eq!(status, 200, "{head}");
    assert!(body.contains("<meta name=\"horch-token\""), "{body}");
    let served = ticked_snapshot(port);
    stop(&mut child);
    assert!(
        close(week_cost(&served["snapshot"]), week_cost(&on_disk)),
        "7d cost {} served, {} on disk",
        week_cost(&served["snapshot"]),
        week_cost(&on_disk)
    );
    assert!(
        !h.state.join("telemetry/server.json").exists(),
        "server.json outlived SIGTERM"
    );
}

#[test]
fn the_hermetic_story() {
    story(false);
}

#[test]
fn the_hermetic_story_with_an_ollama_that_starts_in_7_s() {
    story(true);
}

fn story(slow_ollama: bool) {
    let pass = |step: &str| {
        if !slow_ollama {
            pass(step);
        }
    };
    let mut h = Harness::new("story");
    if slow_ollama {
        h.set("HORCH_FAKE_OLLAMA_DELAY_MS", "7000");
    }
    install_first_halves(&mut h);
    pass("1 fixtures installed (first halves)");
    stage_1_totals(&h);
    pass("2 stage 1 totals equal EXPECTED.md");
    stage_2_after_a_crash(&mut h);
    pass("3 stage 2 totals equal EXPECTED.md, no duplicate key");
    pass("4 a collector killed mid-tick loses and repeats nothing");
    quota_refresh_is_exhausted(&mut h);
    pass("5 quota --refresh: claude exhausted, 7d 1.00, no fake violation");
    route_substitutes(&mut h);
    pass("6 route opus: SUBSTITUTED on codex-sol");
    route_refuses(&mut h);
    pass("7 route opus: REFUSED, exit 3");
    spawn_is_refused(&mut h);
    pass("8 spawn opus: exit 3, ledger unchanged, no pane split");
    serve_and_check(&h);
    assert!(
        !h.calls_of("ollama").is_empty(),
        "the local check ran ollama"
    );
    pass("9 the collector serves / and /api/snapshot with the stored 7d cost");
    no_content_in_the_state_dir(&h);
    pass("10 no content or identity in the state dir");
    usage_equals_cost(&mut h);
    pass("11 usage --json equals cost --json per record");
}

fn places(h: &Harness) -> [(PathBuf, PathBuf); 4] {
    let f = fixtures();
    [
        (f.join("claude"), h.home.join(".claude/projects")),
        (f.join("codex/sessions"), h.home.join(".codex/sessions")),
        (f.join("pi/sessions"), h.home.join(".pi/agent/sessions")),
        (f.join("prime"), h.state.join("prime")),
    ]
}

fn install_first_halves(h: &mut Harness) {
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set(
        "HORCH_PROBE_TIMEOUT_MS",
        horch_e2e::harness::DEADLINE.as_millis().to_string(),
    );
    for (from, to) in &places(h) {
        copy_half(from, to);
    }
    for ledger in ["-work-alpha.json", "-work-beta.json"] {
        let text = std::fs::read_to_string(fixtures().join("ledgers").join(ledger)).unwrap();
        std::fs::write(
            h.state.join(ledger),
            text.replace("{STATE}", &h.state.to_string_lossy()),
        )
        .unwrap();
    }
}

fn collect_once(h: &Harness) -> std::process::Output {
    let out = h.run(&["telemetry", "collect", "--once"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn stage_1_totals(h: &Harness) {
    collect_once(h);
    let ev = events(h);
    assert!(close(total(&ev), 0.0783506), "stage 1 total {}", total(&ev));
    let snap: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/snapshot.json")).unwrap(),
    )
    .unwrap();
    let week = week_cost(&snap);
    assert!(
        close(week, 0.0783506 - 0.00049),
        "stage 1, 7d window {week}"
    );
}

fn stage_2_after_a_crash(h: &mut Harness) {
    for (from, to) in &places(h) {
        copy_tree(from, to);
    }
    h.set("HORCH_NOW", "2026-09-28T18:00:02Z");
    h.set("HORCH_FAULT", "abort-after-append");
    let crashed = h.run(&["telemetry", "collect", "--once"]);
    assert!(!crashed.status.success(), "the fault must stop the tick");
    assert!(
        h.state.join("telemetry/collector.lock").is_dir(),
        "a stale lock is left behind"
    );
    h.unset("HORCH_FAULT");
    let out = collect_once(h);
    assert!(String::from_utf8_lossy(&out.stderr).contains("removed stale telemetry lock"));
    let ev = events(h);
    assert!(close(total(&ev), 0.1565026), "stage 2 total {}", total(&ev));
    no_duplicate_keys(&ev);
}

fn quota_refresh_is_exhausted(h: &mut Harness) {
    h.set("HORCH_FAKE_SCENARIO", "usage_exhausted");
    h.set("HORCH_NOW", "2026-09-28T18:30:00Z");
    let q: Value =
        serde_json::from_slice(&h.run(&["quota", "--refresh", "--json"]).stdout).unwrap();
    assert_eq!(q["pools"]["claude"]["state"], "exhausted");
    let seven = q["pools"]["claude"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["name"] == "7d" && w["scope_model"].is_null())
        .unwrap()
        .clone();
    assert_eq!(seven["used"].as_f64(), Some(1.0));
    assert_eq!(seven["resets_at"], "2026-10-02T13:59:59Z");
    assert!(h.violations().is_empty(), "{:?}", h.violations());
    h.unset("HORCH_FAKE_SCENARIO");
}

fn quota_fixture(name: &str) -> String {
    fixtures()
        .join("quota")
        .join(format!("{name}.json"))
        .to_string_lossy()
        .into_owned()
}

fn route_substitutes(h: &mut Harness) {
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_PROJECT_DIR", "/work/alpha");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set(
        "HORCH_QUOTA_FILE",
        quota_fixture("claude-exhausted-codex-ok"),
    );
    let out = h.run(&["route", "opus"]);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("SUBSTITUTED: opus runs on codex-sol"));
}

fn route_refuses(h: &mut Harness) {
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-exhausted"));
    let out = h.run(&["route", "opus"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("REFUSED: opus cannot start."));
}

fn spawn_is_refused(h: &mut Harness) {
    let ledger = h.state.join("-work-alpha.json");
    let before = std::fs::read(&ledger).unwrap();
    let herdr_calls = h.calls_of("herdr").len();
    let out = h.run(&["spawn", "opus", "--from-pane", "w1:p1"]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(std::fs::read(&ledger).unwrap(), before);
    assert_eq!(
        h.calls_of("herdr").len(),
        herdr_calls,
        "no herdr call, so no pane split"
    );
    h.unset("HORCH_QUOTA_FILE");
    h.unset("HORCH_WORKSPACE_ID");
}

fn no_content_in_the_state_dir(h: &Harness) {
    for p in h
        .state_files()
        .into_iter()
        .filter(|p| p.starts_with(h.state.join("telemetry")))
    {
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        for s in [
            "SENTINEL-CONTENT",
            "sentinel@example.invalid",
            "acct_",
            "user.email",
        ] {
            assert!(!text.contains(s), "{s} in {}", p.display());
        }
    }
}

fn usage_equals_cost(h: &mut Harness) {
    for project in ["/work/alpha", "/work/beta"] {
        h.set("HORCH_PROJECT_DIR", project);
        let usage: Value =
            serde_json::from_slice(&h.run(&["usage", "--json", "--project", project]).stdout)
                .unwrap();
        let cost: Value =
            serde_json::from_slice(&h.run(&["cost", "--json", "--since", "2000-01-01"]).stdout)
                .unwrap();
        for row in cost["rows"].as_array().unwrap() {
            assert_record_equals_cost_row(&usage, row);
        }
    }
}

fn assert_record_equals_cost_row(usage: &Value, row: &Value) {
    let rec = usage["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["record_id"] == row["record_id"])
        .unwrap();
    for class in [
        "input",
        "cache_write_5m",
        "cache_write_1h",
        "cache_read",
        "output",
    ] {
        assert_eq!(
            rec["tokens"][class], row["tokens"][class],
            "{} {class}",
            row["record_id"]
        );
    }
    assert!(close(
        rec["cost_usd"].as_f64().unwrap(),
        row["cost"].as_f64().unwrap()
    ));
}
