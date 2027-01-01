#![cfg(unix)]

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use horch_e2e::harness::{self, copy_tree, fixtures, Harness};
use serde_json::Value;

mod workflows;

const NOW: &str = "2026-09-28T18:00:00Z";
const RANGE: &str = "from=2026-09-01T00:00:00Z&to=2026-09-29T00:00:00Z";

struct Collector {
    child: Child,
}

impl Collector {
    fn start(h: &Harness) -> Collector {
        let child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starting horch telemetry");
        Collector { child }
    }

    fn terminate(&mut self) {
        let pid = self.child.id();
        if let Some(started) = horch_core::procid::start_time(pid) {
            horch_core::procid::signal_same(pid, started, libc::SIGTERM);
        }
        let _ = self.child.wait();
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.terminate();
        }
    }
}

struct Served {
    collector: Collector,
    port: u16,
    token: String,
}

struct Resp {
    status: u16,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

fn parse(text: &str) -> Resp {
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    Resp {
        status: status.unwrap_or(0),
        body: body.to_string(),
    }
}

fn exchange(port: u16, raw: &str) -> Resp {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let end = find(&bytes, b"\r\n\r\n").map_or(bytes.len(), |at| at + 4);
    let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
    if head.contains("transfer-encoding: chunked") {
        bytes = [&bytes[..end], &unchunk(&bytes[end..])].concat();
    }
    parse(&String::from_utf8_lossy(&bytes))
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes.windows(needle.len()).position(|w| w == needle)
}

fn unchunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line) = find(rest, b"\r\n") {
        let size = std::str::from_utf8(&rest[..line]).unwrap();
        let size = usize::from_str_radix(size.trim(), 16).unwrap();
        if size == 0 {
            break;
        }
        let start = line + 2;
        out.extend_from_slice(&rest[start..start + size]);
        rest = &rest[start + size + 2..];
    }
    out
}

fn get(port: u16, path: &str) -> Resp {
    exchange(
        port,
        &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    )
}

fn post(s: &Served, path: &str, body: &str) -> Resp {
    let port = s.port;
    let raw = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\n\
         X-Horch-Token: {}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        s.token,
        body.len()
    );
    exchange(port, &raw)
}

fn ok(s: &Served, path: &str) -> Value {
    let got = get(s.port, path);
    assert_eq!(got.status, 200, "{path}: {}", got.body);
    got.json()
}

fn status_of(s: &Served, path: &str) -> u16 {
    get(s.port, path).status
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    let f = fixtures();
    copy_tree(&f.join("claude"), &h.home.join(".claude/projects"));
    copy_tree(&f.join("codex/sessions"), &h.home.join(".codex/sessions"));
    copy_tree(&f.join("pi/sessions"), &h.home.join(".pi/agent/sessions"));
    for ledger in ["-work-alpha.json", "-work-beta.json"] {
        let text = std::fs::read_to_string(f.join("ledgers").join(ledger)).unwrap();
        let text = text.replace("{STATE}", &h.state.to_string_lossy());
        std::fs::write(h.state.join(ledger), text).unwrap();
    }
    h.set("HORCH_NOW", NOW);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h.set(
        "HORCH_QUOTA_FILE",
        f.join("quota/all-ok.json").to_string_lossy(),
    );
    h
}

fn run_ok(h: &Harness, args: &[&str]) -> String {
    let out = h.run(args);
    assert!(
        out.status.success(),
        "{args:?}\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn serve(h: &Harness) -> Served {
    let collector = Collector::start(h);
    let file = h.state.join("telemetry/server.json");
    let info: Value = harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    });
    let port = u16::try_from(info["port"].as_u64().unwrap()).unwrap();
    let token = harness::page_token(&h.state, port);
    let served = Served {
        collector,
        port,
        token,
    };
    harness::wait_for("a snapshot after 1 tick", || {
        let got = get(port, "/api/snapshot");
        let body: Value = serde_json::from_str(&got.body).ok()?;
        (got.status == 200 && body["server"]["tick_count"].as_u64()? >= 1).then_some(())
    });
    served
}

fn seeded(name: &str) -> (Harness, Value, Served) {
    seed(world(name))
}

fn seed(h: Harness) -> (Harness, Value, Served) {
    run_ok(&h, &["spawn", "opus", "--from-pane", "w1:p1", "--no-tile"]);
    run_ok(
        &h,
        &["quota", "set", "claude", "--window", "7d", "--used", "50%"],
    );
    let usage: Value = serde_json::from_str(&run_ok(&h, &["usage", "--json"])).unwrap();
    let served = serve(&h);
    (h, usage, served)
}

const CLASSES: [&str; 6] = [
    "input",
    "cache_write_5m",
    "cache_write_1h",
    "cache_read",
    "output",
    "reasoning",
];

fn total_tokens(tokens: &Value) -> u64 {
    CLASSES[..5]
        .iter()
        .map(|c| tokens[*c].as_u64().unwrap())
        .sum()
}

fn assert_same_totals(usage: &Value, totals: &Value) {
    for class in CLASSES {
        assert_eq!(
            totals["tokens"][class], usage["tokens"][class],
            "{class}: {totals:#} vs {usage:#}"
        );
    }
    let (a, b) = (
        totals["cost_usd"].as_f64().unwrap(),
        usage["cost_usd"].as_f64().unwrap(),
    );
    assert!((a - b).abs() < 1e-9, "cost {a} vs {b}");
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value:#}"))
        .keys()
        .map(String::as_str)
        .collect()
}

fn assert_has(value: &Value, wanted: &[&str]) {
    let have = keys(value);
    for key in wanted {
        assert!(have.contains(key), "no {key} in {have:?}");
    }
}

#[test]
fn the_snapshot_route_answers_every_section() {
    let (_h, _usage, s) = seeded("tapi-snap");
    let body = ok(&s, "/api/snapshot");
    assert_has(
        &body,
        &["snapshot", "overrides", "server", "filter_options"],
    );
    assert_has(&body["snapshot"], &["pools", "live", "rollups", "insights"]);
    assert_has(
        &body["server"],
        &["url", "port", "pid", "tick_count", "files", "policy"],
    );
    assert_eq!(body["server"]["port"], s.port);
    assert_eq!(body["overrides"]["overrides"][0]["pool"], "claude");
    let pool = &body["snapshot"]["pools"]["claude"];
    assert!(
        pool["windows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["manual"] == true),
        "{pool:#}"
    );
    assert!(body["filter_options"]["projects"]
        .as_array()
        .unwrap()
        .contains(&Value::from("/work/beta")));
}

#[test]
fn the_series_route_gives_dense_buckets_that_add_up_to_the_usage_total() {
    let (_h, usage, s) = seeded("tapi-series");
    let body = ok(&s, &format!("/api/series?metric=tokens&bucket=1d&{RANGE}"));
    let buckets = body["buckets"].as_array().unwrap();
    assert_eq!(buckets.len(), 28, "{body:#}");
    assert_eq!(buckets[0], "2026-09-01T00:00:00Z");
    let series = body["series"].as_array().unwrap();
    assert_eq!(series.len(), 1, "{body:#}");
    assert_eq!(series[0]["values"].as_array().unwrap().len(), 28);
    assert_eq!(series[0]["total"], total_tokens(&usage["total"]["tokens"]));
    let by = ok(
        &s,
        &format!("/api/series?metric=cost&bucket=1w&by=pool&{RANGE}"),
    );
    let keys: Vec<&str> = by["series"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["key"].as_str().unwrap())
        .collect();
    assert!(
        keys.contains(&"claude") && keys.contains(&"codex"),
        "{keys:?}"
    );
    let cost: f64 = by["series"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["total"].as_f64().unwrap())
        .sum();
    let want = usage["total"]["cost_usd"].as_f64().unwrap();
    assert!((cost - want).abs() < 1e-9, "{cost} vs {want}");
}

#[test]
fn the_breakdown_totals_equal_those_of_horch_usage_for_the_same_window() {
    let (h, usage, s) = seeded("tapi-break");
    let all = ok(&s, &format!("/api/breakdown?by=teammate&{RANGE}"));
    assert_same_totals(&usage["total"], &all["totals"]);
    let rows = all["rows"].as_array().unwrap();
    let share: f64 = rows.iter().map(|r| r["share"].as_f64().unwrap()).sum();
    assert!((share - 1.0).abs() < 1e-6, "{share}");

    let since = "2026-09-28T00:00:00Z";
    let recent: Value =
        serde_json::from_str(&run_ok(&h, &["usage", "--json", "--since", since])).unwrap();
    let narrow = ok(
        &s,
        &format!("/api/breakdown?by=pool&from={since}&to=2026-09-29T00:00:00Z"),
    );
    assert_same_totals(&recent["total"], &narrow["totals"]);
    assert!(
        narrow["totals"]["cost_usd"].as_f64() < all["totals"]["cost_usd"].as_f64(),
        "the narrow window holds less"
    );
}

#[test]
fn a_two_key_breakdown_answers_a_pivot_that_adds_up() {
    let (_h, usage, s) = seeded("tapi-pivot");
    let body = ok(&s, &format!("/api/breakdown?by=pool,project&{RANGE}"));
    assert_has(&body, &["row_keys", "col_keys", "cells"]);
    let cost: f64 = body["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cost_usd"].as_f64().unwrap())
        .sum();
    let want = usage["total"]["cost_usd"].as_f64().unwrap();
    assert!((cost - want).abs() < 1e-9, "{cost} vs {want}");
    let filtered = ok(
        &s,
        &format!("/api/breakdown?by=teammate&filter=pool:codex&{RANGE}"),
    );
    let keys: Vec<&str> = filtered["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["key"].as_str().unwrap())
        .collect();
    assert!(
        !keys.is_empty() && keys.iter().all(|k| k.starts_with("codex")),
        "{keys:?}"
    );
}

fn unread_rows(s: &Served) -> Vec<Value> {
    ok(s, "/api/snapshot")["snapshot"]["unread"]
        .as_array()
        .unwrap()
        .clone()
}

fn assert_text_or_null(row: &Value, key: &str) {
    let value = row
        .get(key)
        .unwrap_or_else(|| panic!("no {key} in {row:#}"));
    assert!(value.is_string() || value.is_null(), "{key}: {row:#}");
}

#[test]
fn each_unread_row_names_its_project_teammate_pool_and_last_event() {
    let (_h, _usage, s) = seeded("tapi-unread");
    let rows = unread_rows(&s);
    assert!(!rows.is_empty(), "the seeded world has no unread row");
    for row in &rows {
        for key in ["project", "teammate", "pool", "last_event_at"] {
            assert_text_or_null(row, key);
        }
    }
    let spawned = rows
        .iter()
        .find(|r| r["teammate"] == "opus")
        .unwrap_or_else(|| panic!("no unread row for the spawned opus: {rows:#?}"));
    assert_eq!(spawned["pool"], "claude", "{spawned:#}");
    assert!(spawned["last_event_at"].is_null(), "{spawned:#}");
}

fn usage_counted(row: &Value) -> u64 {
    row["events"]
        .as_u64()
        .unwrap_or_else(|| panic!("no events count in {row:#}"))
}

#[test]
fn each_breakdown_row_cell_and_total_counts_its_usage_events() {
    let (_h, _usage, s) = seeded("tapi-events");
    let one = ok(&s, &format!("/api/breakdown?by=pool&{RANGE}"));
    let rows = one["rows"].as_array().unwrap();
    let total = usage_counted(&one["totals"]);
    assert!(total > 0, "{one:#}");
    assert_eq!(rows.iter().map(usage_counted).sum::<u64>(), total);
    for row in rows {
        assert!(usage_counted(row) >= row["unpriced_events"].as_u64().unwrap());
    }
    let two = ok(&s, &format!("/api/breakdown?by=pool,project&{RANGE}"));
    let cells = two["cells"].as_array().unwrap();
    assert_eq!(cells.iter().map(usage_counted).sum::<u64>(), total);
}

fn unpriced_rows(body: &Value) -> Vec<Value> {
    body["unpriced"].as_array().unwrap().clone()
}

fn with_unpriced_model(name: &str) -> Harness {
    let h = world(name);
    let file = h
        .home
        .join(".claude/projects/-work-alpha/22222222-2222-4222-8222-222222222222.jsonl");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"claude-sonnet-5\""), "{}", file.display());
    let text = text.replace("\"claude-sonnet-5\"", "\"claude-unpriced-0\"");
    std::fs::write(&file, text).unwrap();
    h
}

#[test]
fn each_unpriced_breakdown_row_gives_its_last_event_and_usage_json_stays_the_same() {
    let (_h, usage, s) = seed(with_unpriced_model("tapi-unpriced"));
    for by in ["pool", "pool,project"] {
        let body = ok(&s, &format!("/api/breakdown?by={by}&{RANGE}"));
        let rows = unpriced_rows(&body);
        assert!(
            !rows.is_empty(),
            "the fixture has no unpriced event: {body:#}"
        );
        for row in &rows {
            let at = row["last_event_at"]
                .as_str()
                .unwrap_or_else(|| panic!("{row:#}"));
            assert!(
                ("2026-09-01T00:00:00Z".."2026-09-29T00:00:00Z").contains(&at),
                "{at}"
            );
        }
    }
    let usage_rows = unpriced_rows(&usage);
    assert!(!usage_rows.is_empty(), "{usage:#}");
    for row in &usage_rows {
        assert_eq!(keys(row), ["events", "model", "tokens"], "{row:#}");
    }
}

#[test]
fn the_invocations_route_answers_every_mode() {
    let (_h, _usage, s) = seeded("tapi-inv");
    let rows = ok(&s, &format!("/api/invocations?{RANGE}"));
    assert_has(
        &rows,
        &["total", "limit", "offset", "complete_since", "rows"],
    );
    let spawned = rows["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requested"] == "opus" && r["invocation_id"] != Value::Null)
        .unwrap_or_else(|| panic!("no opus row: {rows:#}"));
    assert_eq!(spawned["outcome"], "spawned");
    assert!(rows["total"].as_u64().unwrap() >= 2, "backfilled rows too");

    let page = ok(&s, &format!("/api/invocations?limit=1&offset=1&{RANGE}"));
    assert_eq!(page["rows"].as_array().unwrap().len(), 1);
    assert_eq!(page["total"], rows["total"]);

    let breakdown = ok(
        &s,
        &format!("/api/invocations?mode=breakdown&by=requested&{RANGE}"),
    );
    assert!(breakdown["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["key"] == "opus" && r["spawned"] == 1));
    let series = ok(
        &s,
        &format!("/api/invocations?mode=series&bucket=1d&{RANGE}"),
    );
    assert_eq!(series["buckets"].as_array().unwrap().len(), 28);
    let flows = ok(&s, &format!("/api/invocations?mode=flows&{RANGE}"));
    assert!(!flows["links"].as_array().unwrap().is_empty(), "{flows:#}");
    let rhythm = ok(&s, &format!("/api/invocations?mode=rhythm&{RANGE}"));
    let counts = rhythm["counts"].as_array().unwrap();
    assert_eq!(counts.len(), 7);
    assert!(counts.iter().all(|day| day.as_array().unwrap().len() == 24));
}

#[test]
fn the_sessions_routes_answer_a_list_and_a_detail() {
    let (_h, _usage, s) = seeded("tapi-sess");
    let list = ok(&s, &format!("/api/sessions?sort=cost&{RANGE}"));
    assert_has(&list, &["total", "live_count", "limit", "offset", "rows"]);
    let rows = list["rows"].as_array().unwrap();
    assert!(rows.len() >= 6, "{list:#}");
    let costs: Vec<f64> = rows
        .iter()
        .map(|r| r["cost_usd"].as_f64().unwrap())
        .collect();
    assert!(costs.windows(2).all(|w| w[0] >= w[1]), "{costs:?}");
    let found = ok(&s, &format!("/api/sessions?q=CODEX-SOL&{RANGE}"));
    assert!(found["total"].as_u64().unwrap() >= 1, "{found:#}");
    assert!(found["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["teammate"].as_str().unwrap().contains("codex-sol")));

    let detail = ok(&s, "/api/session/rec-a2");
    assert_has(
        &detail,
        &["session", "invocation", "task", "turns", "context"],
    );
    assert_eq!(detail["session"]["record_id"], "rec-a2");
    let turns = detail["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2, "{detail:#}");
    assert_eq!(turns[0]["event_id"], "msg_d");
    assert!(turns[1]["cumulative_cost_usd"].as_f64() > turns[0]["cumulative_cost_usd"].as_f64());
}

fn run_fake_herdr(h: &Harness, args: &[&str]) {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    let out = cmd.args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn focus_calls(h: &Harness) -> Vec<String> {
    h.calls_of("herdr")
        .iter()
        .filter_map(|call| {
            let argv: Vec<&str> = call["argv"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            (argv.get(1) == Some(&"focus")).then(|| argv.join(" "))
        })
        .collect()
}

#[test]
fn the_agents_route_lists_each_live_pane_and_the_focus_route_jumps_to_one() {
    let (h, _usage, s) = seeded("tapi-agents");
    let list = ok(&s, "/api/agents");
    let rows = list["rows"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|r| r["reachable"] == true)
        .unwrap_or_else(|| panic!("no reachable row in {list:#}"));
    assert_has(
        row,
        &[
            "record_id",
            "role",
            "teammate",
            "kind",
            "agent",
            "model",
            "project",
            "task_head",
            "cost_usd",
            "started_at",
            "last_event_at",
            "state",
            "agent_status",
            "backend",
            "workspace_id",
            "pane_id",
            "reachable",
        ],
    );
    assert_eq!(row["backend"], "herdr");
    assert_eq!(row["workspace_id"], "w1");
    let pane = row["pane_id"].as_str().unwrap().to_string();
    let id = row["record_id"].as_str().unwrap().to_string();
    let states = ["needs_input", "working", "idle", "finished"];
    for r in rows {
        assert!(states.contains(&r["state"].as_str().unwrap()), "{r:#}");
    }
    assert_eq!(focus_calls(&h), Vec::<String>::new(), "a read focused");

    let body = serde_json::json!({ "record_id": id }).to_string();
    let got = post(&s, "/api/focus", &body);
    assert_eq!(got.status, 200, "{}", got.body);
    assert_eq!(got.json()["ok"], true);
    assert_eq!(got.json()["pane_id"], pane.as_str());
    assert_eq!(focus_calls(&h), vec![format!("agent focus {pane}")]);

    let gone = post(&s, "/api/focus", r#"{"record_id":"rec-none"}"#);
    assert_eq!(gone.status, 404, "{}", gone.body);
    for bad in ["", "{}", r#"{"record_id":1}"#, r#"{"pane_id":"w1:p1"}"#] {
        assert_eq!(post(&s, "/api/focus", bad).status, 400, "{bad}");
    }
    assert_eq!(focus_calls(&h).len(), 1, "a refused request focused");
}

#[test]
fn the_agents_route_reads_the_state_of_a_pane_from_the_pane_host() {
    let (h, _usage, s) = seeded("tapi-agents-state");
    let state_of = |pane: &str| {
        let list = ok(&s, "/api/agents");
        let rows = list["rows"].as_array().unwrap().clone();
        rows.into_iter()
            .find(|r| r["pane_id"] == pane)
            .map(|r| (r["state"].clone(), r["agent_status"].clone()))
    };
    let list = ok(&s, "/api/agents");
    let pane = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["reachable"] == true)
        .and_then(|r| r["pane_id"].as_str())
        .unwrap()
        .to_string();
    for (status, state) in [
        ("blocked", "needs_input"),
        ("working", "working"),
        ("idle", "idle"),
        ("done", "idle"),
    ] {
        run_fake_herdr(&h, &["pane", "test-state", &pane, "--status", status]);
        let (got, seen) = state_of(&pane).unwrap();
        assert_eq!(got, state, "{status}");
        assert_eq!(seen, status);
    }
}

#[test]
fn the_quota_history_route_lists_the_manual_step() {
    let (_h, _usage, s) = seeded("tapi-quota");
    let body = ok(&s, &format!("/api/quota/history?pool=claude&{RANGE}"));
    let entries = body["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{body:#}");
    assert_eq!(entries[0]["source"], "manual");
    assert_eq!(entries[0]["action"], "set");
    assert_eq!(entries[0]["window"], "7d");
    assert_eq!(entries[0]["used"], 0.5);
    let none = ok(&s, &format!("/api/quota/history?pool=codex&{RANGE}"));
    assert!(none["entries"].as_array().unwrap().is_empty());
}

const BAD_VALUES: [(&str, &str); 17] = [
    ("/api/series?metric=joules", "joules"),
    ("/api/series?bucket=2h", "2h"),
    ("/api/series?by=colour", "colour"),
    (
        "/api/series?from=2026-09-29T00:00:00Z&to=2026-09-01T00:00:00Z",
        "from",
    ),
    ("/api/breakdown", "by"),
    ("/api/breakdown?by=a,b,c", "by"),
    ("/api/breakdown?by=teammate&filter=colour:red", "colour"),
    ("/api/invocations?limit=5000", "limit"),
    ("/api/invocations?mode=pie", "pie"),
    ("/api/sessions?sort=size", "size"),
    ("/api/sessions?live_only=maybe", "maybe"),
    ("/api/session/%zz", "%zz"),
    ("/api/quota/history?from=yesterday", "yesterday"),
    ("/api/quota/history?to=tomorrow", "tomorrow"),
    ("/api/journal?date=28-09-2026", "28-09-2026"),
    ("/api/journal?tz_offset=later", "later"),
    ("/api/journal?filter=colour:red", "colour"),
];

const MISSING: [&str; 9] = [
    "/api/snapshot/x",
    "/api/series/x",
    "/api/breakdown/x",
    "/api/invocations/x",
    "/api/sessions/x",
    "/api/session/no-such-record",
    "/api/quota/history/x",
    "/api/nothing",
    "/nothing",
];

#[test]
fn a_bad_value_answers_400_and_an_unknown_route_answers_404_in_json() {
    let (_h, _usage, s) = seeded("tapi-errors");
    for (path, named) in BAD_VALUES {
        let got = get(s.port, path);
        assert_eq!(got.status, 400, "{path}: {}", got.body);
        let message = got.json()["error"].as_str().unwrap().to_string();
        assert!(message.contains(named), "{path}: {message}");
    }
    for path in MISSING {
        let got = get(s.port, path);
        assert_eq!(got.status, 404, "{path}: {}", got.body);
        assert!(got.json()["error"].is_string(), "{path}: {}", got.body);
    }
    assert_eq!(status_of(&s, "/api/session/rec-a2"), 200);
}

fn hook_line(id: &str, ts: &str, session: &str, kind: &str, project: &str) -> String {
    serde_json::json!({
        "event_id": format!("{id:0>24}"),
        "ts": ts,
        "harness": "claude",
        "session_id": session,
        "kind": kind,
        "project": project,
        "prompt_preview": format!("work in {project}"),
    })
    .to_string()
}

fn write_hooks(h: &Harness, month: &str, lines: &[String]) {
    let dir = horch_core::telemetry::dir(&h.state);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("hooks-{month}.jsonl"));
    std::fs::write(file, lines.join("\n") + "\n").unwrap();
}

fn wait_for_summary(h: &Harness, month: &str, session: &str) {
    let file =
        horch_core::telemetry::dir(&h.state).join(format!("journal-summaries-{month}.jsonl"));
    harness::wait_for("the stored session summary", || {
        let text = std::fs::read_to_string(&file).ok()?;
        let mut lines = text.lines().filter_map(|l| serde_json::from_str(l).ok());
        lines
            .any(|l: Value| l["session_id"] == session)
            .then_some(())
    });
}

fn operator_sessions(day: &Value) -> Vec<&str> {
    let list = day["operator"].as_array().unwrap();
    list.iter()
        .map(|o| o["session_id"].as_str().unwrap())
        .collect()
}

#[test]
fn the_journal_route_answers_the_same_json_as_horch_journal_for_recent_and_old_days() {
    let mut h = world("tapi-journal");
    h.set("HORCH_TZ_OFFSET", "+02:00");
    write_hooks(
        &h,
        "2026-09",
        &[
            hook_line(
                "t1",
                "2026-09-28T09:00:00Z",
                "s-today",
                "prompt",
                "/work/alpha",
            ),
            hook_line(
                "t2",
                "2026-09-28T09:30:00Z",
                "s-today",
                "session_end",
                "/work/alpha",
            ),
        ],
    );
    write_hooks(
        &h,
        "2026-08",
        &[
            hook_line(
                "o1",
                "2026-08-01T10:00:00Z",
                "s-old",
                "prompt",
                "/work/beta",
            ),
            hook_line(
                "o2",
                "2026-08-01T11:00:00Z",
                "s-old",
                "session_end",
                "/work/beta",
            ),
        ],
    );
    let s = serve(&h);
    wait_for_summary(&h, "2026-09", "s-today");
    let cases = [
        (
            "date=2026-09-28",
            vec!["--date", "2026-09-28"],
            vec!["s-today"],
        ),
        (
            "date=2026-08-01",
            vec!["--date", "2026-08-01"],
            vec!["s-old"],
        ),
        (
            "date=2026-09-28&filter=project:/work/beta",
            vec!["--date", "2026-09-28", "--project", "/work/beta"],
            vec![],
        ),
        ("", vec![], vec!["s-today"]),
    ];
    for (query, args, sessions) in cases {
        let served = ok(&s, &format!("/api/journal?{query}"));
        let cli = [&["journal", "--json"], args.as_slice()].concat();
        let printed: Value = serde_json::from_str(&run_ok(&h, &cli)).unwrap();
        assert_eq!(served, printed, "{query}");
        assert_eq!(operator_sessions(&served), sessions, "{query}");
    }
}

fn first_name(list: &Value) -> String {
    list.as_array()
        .and_then(|l| l.first())
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("an empty picker list: {list}"))
        .to_string()
}

fn assert_skill_graph_views(s: &Served, summary: &Value) {
    let teammate = first_name(&summary["teammate_names"]);
    let body = ok(s, &format!("/api/skill-graph/teammate/{teammate}?{RANGE}"));
    assert_has(
        &body,
        &[
            "name", "sessions", "links", "skills", "findings", "from", "to",
        ],
    );
    assert_eq!(body["name"], teammate.as_str());
    let skill = first_name(&summary["skill_ids"]);
    let body = ok(s, &format!("/api/skill-graph/skill/{skill}?{RANGE}"));
    assert_has(
        &body,
        &[
            "id",
            "intent",
            "kind",
            "digest",
            "triggers",
            "teammates",
            "scenes",
            "topics",
            "findings",
        ],
    );
    let body = ok(s, &format!("/api/skill-graph/gaps?severity=medium&{RANGE}"));
    let gaps = body["gaps"].as_array().unwrap();
    assert!(gaps.iter().all(|g| g["severity"] == "medium"), "{body}");
}

#[test]
fn the_skill_graph_routes_answer_with_0_sessions_and_refuse_bad_input() {
    let h = world("tapi-skill-graph");
    let s = serve(&h);
    let summary = ok(&s, &format!("/api/skill-graph/summary?{RANGE}"));
    assert_has(
        &summary,
        &[
            "teammates",
            "skills",
            "links",
            "stale",
            "missing",
            "gaps",
            "teammate_names",
            "skill_ids",
        ],
    );
    assert_has(&summary["gaps"], &["high", "medium", "low"]);
    assert_skill_graph_views(&s, &summary);
    for path in [
        "/api/skill-graph/teammate/nobody",
        "/api/skill-graph/skill/no-such-skill",
    ] {
        assert_eq!(status_of(&s, path), 404, "{path}");
    }
    for path in [
        "/api/skill-graph/gaps?severity=urgent",
        "/api/skill-graph/gaps?from=yesterday",
        "/api/skill-graph/summary?to=soon",
        "/api/skill-graph/teammate/",
    ] {
        let got = get(s.port, path);
        assert_eq!(got.status, 400, "{path}: {}", got.body);
        assert!(got.json()["error"].is_string(), "{path}");
    }
}

const SET_80: &str = r#"{"action":"set","pool":"claude","windows":[{"window":"7d","used":0.8}]}"#;
const SET_30: &str = r#"{"action":"set","pool":"claude","windows":[{"window":"7d","used":0.3}]}"#;
const CLEAR_ALL: &str = r#"{"action":"clear","pool":"claude"}"#;

const BAD_BODIES: [&str; 9] = [
    "{",
    r#"{"action":"explode","pool":"claude"}"#,
    r#"{"action":"set","pool":"nowhere","windows":[{"window":"7d","used":0.5}]}"#,
    r#"{"action":"set","pool":"claude","windows":[{"window":"7d","used":1.5}]}"#,
    r#"{"action":"set","pool":"claude","windows":[{"window":"soon","used":0.5}]}"#,
    r#"{"action":"set","pool":"claude","hold":"forever","windows":[{"window":"7d","used":0.5}]}"#,
    r#"{"action":"force_state","pool":"claude","state":"broken"}"#,
    r#"{"action":"force_state","pool":"claude","state":"tight","resets_at":"someday"}"#,
    r#"{"action":"clear"}"#,
];

fn window_named(reading: &Value, name: &str) -> Value {
    reading["windows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no {name} window: {reading:#}"))
}

#[test]
fn the_override_route_refuses_a_bad_body_and_applies_a_good_one() {
    let (_h, _usage, s) = seeded("tapi-write");
    for body in BAD_BODIES {
        let got = post(&s, "/api/quota/override", body);
        assert_eq!(got.status, 400, "{body}: {}", got.body);
        assert!(got.json()["error"].is_string(), "{body}: {}", got.body);
    }
    let long = format!(
        r#"{{"action":"force_state","pool":"claude","state":"tight","note":"{}"}}"#,
        "n".repeat(241)
    );
    assert_eq!(post(&s, "/api/quota/override", &long).status, 400);

    let set = post(&s, "/api/quota/override", SET_80);
    assert_eq!(set.status, 200, "{}", set.body);
    let reading = set.json()["reading"].clone();
    let window = window_named(&reading, "7d");
    assert_eq!(window["used"], 0.8, "{window:#}");
    assert_eq!(window["manual"], true, "{window:#}");
    assert_ne!(window["probe_used"], Value::Null, "{window:#}");
    let snapshot = ok(&s, "/api/snapshot");
    assert_eq!(snapshot["overrides"]["overrides"][0]["used"], 0.8);

    let forced = r#"{"action":"force_state","pool":"claude","state":"exhausted","hold":"pinned"}"#;
    assert_eq!(post(&s, "/api/quota/override", forced).status, 200);
    let after = ok(&s, "/api/snapshot");
    assert_eq!(
        after["snapshot"]["pools"]["claude"]["manual_state"],
        "exhausted"
    );
    let history = ok(&s, &format!("/api/quota/history?pool=claude&{RANGE}"));
    assert_eq!(
        history["entries"].as_array().unwrap().len(),
        3,
        "{history:#}"
    );

    let clear = post(&s, "/api/quota/override", CLEAR_ALL);
    assert_eq!(clear.status, 200, "{}", clear.body);
    let cleared = ok(&s, "/api/snapshot");
    assert!(cleared["overrides"]["overrides"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(cleared["overrides"]["state_overrides"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn the_refresh_route_answers_after_a_forced_tick() {
    let (_h, _usage, s) = seeded("tapi-refresh");
    let before = ok(&s, "/api/snapshot")["server"]["tick_count"]
        .as_u64()
        .unwrap();
    let got = post(&s, "/api/refresh", "");
    assert_eq!(got.status, 200, "{}", got.body);
    let body = got.json();
    assert_eq!(body["ok"], true);
    assert!(body["generated_at"].is_string(), "{body:#}");
    let after = ok(&s, "/api/snapshot")["server"]["tick_count"]
        .as_u64()
        .unwrap();
    assert!(after > before, "{after} after {before}");
}

struct Stream {
    tcp: TcpStream,
    buf: String,
    head: String,
}

fn open_stream(port: u16) -> Stream {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let raw = format!("GET /api/stream HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n");
    tcp.write_all(raw.as_bytes()).unwrap();
    let mut stream = Stream {
        tcp,
        buf: String::new(),
        head: String::new(),
    };
    stream.head = stream
        .until("\r\n\r\n", harness::DEADLINE)
        .unwrap_or_default();
    stream
}

impl Stream {
    fn status(&self) -> u16 {
        parse(&self.head).status
    }

    fn read_some(&mut self) -> bool {
        let mut chunk = [0u8; 8192];
        match self.tcp.read(&mut chunk) {
            Ok(0) => false,
            Ok(n) => {
                self.buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                true
            }
            Err(e) => matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
        }
    }

    fn until(&mut self, end: &str, limit: Duration) -> Option<String> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(at) = self.buf.find(end) {
                let part = self.buf[..at].to_string();
                self.buf.drain(..at + end.len());
                return Some(part);
            }
            if Instant::now() >= deadline || !self.read_some() {
                return None;
            }
        }
    }

    fn frame(&mut self) -> (u64, Value) {
        let block = self
            .until("\n\n", harness::DEADLINE)
            .expect("a frame before the deadline");
        let mut lines = block.lines();
        assert_eq!(lines.next(), Some("event: snapshot"), "{block}");
        let id = lines.next().unwrap().strip_prefix("id: ").unwrap();
        let data = lines.next().unwrap().strip_prefix("data: ").unwrap();
        (id.parse().unwrap(), serde_json::from_str(data).unwrap())
    }

    fn ended(&mut self) -> bool {
        let deadline = Instant::now() + harness::DEADLINE;
        while Instant::now() < deadline {
            let mut chunk = [0u8; 8192];
            match self.tcp.read(&mut chunk) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(_) => return false,
            }
        }
        false
    }
}

#[test]
fn the_stream_sends_a_first_frame_and_a_second_one_after_an_override() {
    let (_h, _usage, s) = seeded("tapi-sse");
    let mut stream = open_stream(s.port);
    assert_eq!(stream.status(), 200, "{}", stream.head);
    let head = stream.head.to_ascii_lowercase();
    assert!(head.contains("content-type: text/event-stream"), "{head}");
    assert!(head.contains("cache-control: no-cache"), "{head}");
    let (first, body) = stream.frame();
    assert_has(
        &body,
        &["snapshot", "overrides", "server", "filter_options"],
    );
    assert_eq!(body["overrides"]["overrides"][0]["used"], 0.5);

    assert_eq!(post(&s, "/api/quota/override", SET_80).status, 200);
    let used = |body: &Value| body["overrides"]["overrides"][0]["used"].clone();
    let (mut second, mut changed) = stream.frame();
    while used(&changed) == 0.5 {
        (second, changed) = stream.frame();
    }
    assert!(second > first, "{second} after {first}");
    assert_eq!(used(&changed), 0.8);
}

#[test]
fn the_stream_ends_cleanly_when_the_collector_gets_sigterm() {
    let (h, _usage, mut s) = seeded("tapi-sigterm");
    let mut stream = open_stream(s.port);
    stream.frame();
    s.collector.terminate();
    assert!(stream.ended(), "the stream did not reach its end");
    assert!(!h.state.join("telemetry/server.json").exists());
}

fn toggle(s: &Served, turn: &mut u32) {
    *turn += 1;
    let body = if (*turn).is_multiple_of(2) {
        SET_30
    } else {
        SET_80
    };
    assert_eq!(post(s, "/api/quota/override", body).status, 200);
}

#[test]
fn a_17th_stream_gets_503_and_a_closed_stream_frees_its_slot() {
    let (_h, _usage, s) = seeded("tapi-slots");
    let mut open: Vec<Stream> = (0..16).map(|_| open_stream(s.port)).collect();
    assert!(open.iter().all(|stream| stream.status() == 200));
    let refused = open_stream(s.port);
    assert_eq!(refused.status(), 503, "{}", refused.head);
    drop(refused);

    open.remove(0);
    let mut turn = 0;
    let freed = harness::wait_for("a free stream slot", || {
        let stream = open_stream(s.port);
        if stream.status() == 200 {
            return Some(stream);
        }
        toggle(&s, &mut turn);
        None
    });
    assert_eq!(freed.status(), 200);
    assert_eq!(open_stream(s.port).status(), 503, "only 1 slot was free");
}

const SENTINELS: [&str; 3] = ["SENTINEL-CONTENT", "sentinel@example.invalid", "acct_"];

fn assert_clean(text: &str, what: &str) {
    for sentinel in SENTINELS {
        assert!(!text.contains(sentinel), "{sentinel} in {what}");
    }
}

fn session_ids(s: &Served) -> Vec<String> {
    let list = ok(s, &format!("/api/sessions?{RANGE}"));
    list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["record_id"].as_str().unwrap().to_string())
        .collect()
}

fn corpus_holds_sentinels(h: &Harness) -> bool {
    let ledger = std::fs::read_to_string(h.state.join("-work-alpha.json")).unwrap();
    let transcript = h
        .home
        .join(".claude/projects/-work-alpha/22222222-2222-4222-8222-222222222222.jsonl");
    ledger.contains("SENTINEL-CONTENT")
        && std::fs::read_to_string(transcript)
            .unwrap()
            .contains("SENTINEL-CONTENT")
}

#[test]
fn no_response_and_no_telemetry_file_holds_content_or_identity() {
    let (h, _usage, s) = seeded("tapi-tel11");
    assert!(corpus_holds_sentinels(&h), "the fixture lost its sentinels");
    let mut paths = vec![
        "/".to_string(),
        "/assets/app.js".to_string(),
        "/api/snapshot".to_string(),
        format!("/api/series?by=teammate&{RANGE}"),
        format!("/api/breakdown?by=teammate,project&{RANGE}"),
        format!("/api/invocations?{RANGE}"),
        format!("/api/sessions?{RANGE}"),
        format!("/api/quota/history?{RANGE}"),
    ];
    paths.extend(
        session_ids(&s)
            .iter()
            .map(|id| format!("/api/session/{id}")),
    );
    for path in &paths {
        let got = get(s.port, path);
        assert_eq!(got.status, 200, "{path}");
        assert_clean(&got.body, path);
    }
    let (_id, frame) = open_stream(s.port).frame();
    assert_clean(&frame.to_string(), "the first stream frame");
    assert_clean(
        &post(&s, "/api/quota/override", SET_80).body,
        "an override reply",
    );
    assert_clean(&post(&s, "/api/refresh", "").body, "a refresh reply");
    for file in h.state_files() {
        if file.starts_with(h.state.join("telemetry")) {
            let bytes = std::fs::read(&file).unwrap_or_default();
            assert_clean(
                &String::from_utf8_lossy(&bytes),
                &file.display().to_string(),
            );
        }
    }
}
