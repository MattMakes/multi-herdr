use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant};

use horch_e2e::harness::{self, copy_tree, fixtures, Harness};
use serde_json::Value;

pub(crate) const NOW: &str = "2026-09-28T18:00:00Z";

pub(crate) fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

pub(crate) fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

pub(crate) fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "not JSON ({e}):\nstdout: {}\nstderr: {}",
            stdout(o),
            stderr(o)
        )
    })
}

pub(crate) fn corpus(name: &str) -> Harness {
    let mut h = Harness::new(name);
    let f = fixtures();
    copy_tree(&f.join("claude"), &h.home.join(".claude/projects"));
    copy_tree(&f.join("codex/sessions"), &h.home.join(".codex/sessions"));
    copy_tree(&f.join("pi/sessions"), &h.home.join(".pi/agent/sessions"));
    copy_tree(&f.join("prime"), &h.state.join("prime"));
    for ledger in ["-work-alpha.json", "-work-beta.json"] {
        let text = std::fs::read_to_string(f.join("ledgers").join(ledger)).unwrap();
        let text = text.replace("{STATE}", &h.state.to_string_lossy());
        std::fs::write(h.state.join(ledger), text).unwrap();
    }
    if h.has_sqlite3() {
        let db = h.home.join(".local/share/opencode/opencode.db");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let sql = std::fs::read_to_string(f.join("opencode/opencode.sql")).unwrap();
        let mut child = std::process::Command::new(h.bin.join("sqlite3"))
            .arg(&db)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(sql.as_bytes())
            .unwrap();
        let ok = child.wait().unwrap();
        assert!(ok.success());
    }
    h.set("HORCH_NOW", NOW);
    h.set(
        "HORCH_PROBE_TIMEOUT_MS",
        horch_e2e::harness::DEADLINE.as_millis().to_string(),
    );
    h
}

pub(crate) fn stored_records(h: &Harness, slug: &str) -> Option<Vec<Value>> {
    let store = horch_core::execution::store::ExecutionStore::in_db(
        &h.state,
        &h.state.join(horch_core::execution::store::STATE_DB),
        slug,
    );
    serde_json::from_str(&store.stored_json().ok()?).ok()
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    harness::wait_for(what, || f().then_some(()));
}

#[cfg(unix)]
fn stop_collector_in(state: &Path) {
    let info = state.join("telemetry/collector.json");
    let record = std::fs::read_to_string(&info)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    let pid = record["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
    let start = record["pid_start"].as_u64();
    if let (Some(pid), Some(start)) = (pid, start) {
        if !horch_core::procid::is_same(pid, start) {
            return;
        }
        let _ = std::process::Command::new("/bin/kill")
            .arg(pid.to_string())
            .status();
        let until = Instant::now() + Duration::from_secs(120);
        while info.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(unix)]
pub(crate) struct CollectorGuard(pub(crate) PathBuf);

#[cfg(unix)]
impl Drop for CollectorGuard {
    fn drop(&mut self) {
        let until = Instant::now() + harness::DEADLINE;
        while self.0.join("telemetry/start.json").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        stop_collector_in(&self.0);
    }
}

#[cfg(unix)]
#[test]
fn nfr_01_no_real_binaries() {
    let h = Harness::new("nfr01");
    for name in ["claude", "codex", "herdr", "pi", "ollama"] {
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.arg("-c").arg(format!("command -v {name}"));
        h.seal(&mut cmd);
        let out = cmd.output().unwrap();
        let found = stdout(&out).trim().to_string();
        assert!(
            Path::new(&found).starts_with(&h.bin),
            "{name} resolves to {found:?}, outside the fakes dir"
        );
    }
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c").arg("/usr/bin/env");
    h.seal(&mut cmd);
    let env = stdout(&cmd.output().unwrap());
    for key in [
        "HORCH_CLAUDE_BIN",
        "HORCH_CODEX_BIN",
        "HORCH_HERDR_BIN",
        "HORCH_PI_BIN",
        "HORCH_OLLAMA_BIN",
    ] {
        let line = env
            .lines()
            .find(|l| l.starts_with(&format!("{key}=")))
            .unwrap();
        assert!(line.contains(&*h.bin.to_string_lossy()), "{line}");
    }
    assert!(!env.lines().any(|l| l.starts_with("ANTHROPIC_API_KEY=")));
}

#[test]
fn tel_10_usage_equals_cost() {
    let mut h = corpus("tel10");
    for project in ["/work/alpha", "/work/beta"] {
        h.set("HORCH_PROJECT_DIR", project);
        let usage = json(&h.run(&["usage", "--json", "--project", project]));
        let cost = json(&h.run(&["cost", "--json", "--since", "2000-01-01"]));
        let rows = cost["rows"].as_array().unwrap();
        assert!(!rows.is_empty(), "{project}");
        for row in rows {
            let id = row["record_id"].as_str().unwrap();
            let rec = usage["records"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["record_id"] == id)
                .unwrap_or_else(|| panic!("{id} missing from horch usage"));
            for class in [
                "input",
                "cache_write_5m",
                "cache_write_1h",
                "cache_read",
                "output",
            ] {
                assert_eq!(rec["tokens"][class], row["tokens"][class], "{id} {class}");
            }
            let (a, b) = (
                rec["cost_usd"].as_f64().unwrap(),
                row["cost"].as_f64().unwrap(),
            );
            assert!((a - b).abs() < 1e-6, "{id}: usage {a} vs cost {b}");
        }
    }
}

#[test]
fn tel_11_no_content_or_identity_persisted() {
    let mut h = corpus("tel11");
    h.set("HORCH_FAKE_SCENARIO", "usage_exhausted");
    assert!(h.run(&["usage", "--json"]).status.success());
    assert!(h.run(&["quota", "--refresh", "--json"]).status.success());
    assert!(h.run(&["telemetry", "collect", "--once"]).status.success());
    let files: Vec<PathBuf> = h
        .state_files()
        .into_iter()
        .filter(|p| p.starts_with(h.state.join("telemetry")))
        .collect();
    assert!(files.iter().any(|p| p.ends_with("quota.json")));
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        for s in [
            "SENTINEL-CONTENT",
            "sentinel@example.invalid",
            "acct_",
            "user.email",
            "You've hit",
        ] {
            assert!(!text.contains(s), "{s} in {}", p.display());
        }
    }
}

#[cfg(unix)]
#[test]
fn tel_02_fleet_writes_orchestrator_record() {
    let mut h = Harness::new("tel02");
    let _collector = CollectorGuard(h.state.clone());
    h.set("HORCH_FAKE_SCENARIO", "exec");
    let project = h.project.to_string_lossy().into_owned();
    let out = h.run(&["fleet", "--cwd", &project]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    wait_for("the orchestrator's claude", || {
        h.calls_of("claude").iter().any(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "--session-id"))
        })
    });
    let claude = h
        .calls_of("claude")
        .into_iter()
        .find(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "--session-id"))
        })
        .unwrap();
    let argv: Vec<String> = serde_json::from_value(claude["argv"].clone()).unwrap();
    let sid = &argv[argv.iter().position(|a| a == "--session-id").unwrap() + 1];
    let slug: String = project
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                b as char
            } else {
                '-'
            }
        })
        .collect();
    let mut orch = Value::Null;
    wait_for("the orchestrator record in the ledger", || {
        let found = stored_records(&h, &slug)
            .and_then(|rs| rs.into_iter().find(|r| r["kind"] == "orchestrator"));
        found.map(|r| orch = r).is_some()
    });
    assert_eq!(orch["session_id"].as_str(), Some(sid.as_str()));
    assert_eq!(orch["role"], "orchestrator");
    assert_eq!(orch["task"], "(orchestrating)");
}

#[cfg(unix)]
#[test]
fn tel_02_fleet_records_the_orchestrators_plugin_skills() {
    let mut h = Harness::new("tel02p");
    let _collector = CollectorGuard(h.state.clone());
    h.set("HORCH_FAKE_SCENARIO", "exec");
    let root = h.home.join("plugins/code");
    std::fs::create_dir_all(root.join(".claude-plugin")).unwrap();
    std::fs::write(
        root.join(".claude-plugin/plugin.json"),
        r#"{"name":"code","version":"1.2.0"}"#,
    )
    .unwrap();
    for skill in ["review", "lint"] {
        let dir = root.join("skills").join(skill);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {skill}\ndescription: Plugin {skill}.\n---\nbody\n"),
        )
        .unwrap();
    }
    let teammates = h.home.join(".config/horch/teammates");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates"),
        &teammates,
    );
    let builtin = std::fs::read_to_string(teammates.join("orchestrator.md")).unwrap();
    assert!(builtin.contains("\nagent: claude\n"));
    let overlay = builtin.replacen(
        "\nagent: claude\n",
        "\nagent: claude\nplugin_dirs: [~/plugins/code]\nplugin_skills:\n  code: [review]\n",
        1,
    );
    std::fs::write(teammates.join("orchestrator.md"), overlay).unwrap();
    h.set("HORCH_TEAMMATES_DIR", teammates.to_string_lossy());

    let project = h.project.to_string_lossy().into_owned();
    let out = h.run(&["fleet", "--cwd", &project]);
    assert!(out.status.success(), "{}\n{}", stdout(&out), stderr(&out));
    wait_for("the orchestrator's claude", || {
        h.calls_of("claude").iter().any(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "--session-id"))
        })
    });
    let slug: String = project
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                b as char
            } else {
                '-'
            }
        })
        .collect();
    let mut orch = Value::Null;
    wait_for("the orchestrator record in the ledger", || {
        let found = stored_records(&h, &slug)
            .and_then(|rs| rs.into_iter().find(|r| r["kind"] == "orchestrator"));
        found.map(|r| orch = r).is_some()
    });
    let skills = orch["skills"].as_array().unwrap();
    let ids: Vec<&str> = skills.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"code:review"), "{ids:?}");
    assert!(ids.contains(&"orchestrate"), "{ids:?}");
    assert!(!ids.contains(&"code:lint"), "{ids:?}");
    let review = skills.iter().find(|s| s["id"] == "code:review").unwrap();
    assert_eq!(review["source"], "plugin:code@inline", "{review}");
    assert!(
        review["version"].as_str().unwrap().starts_with("1.2.0+"),
        "{review}"
    );
}

#[test]
fn tel_02_resume_refuses_orchestrator() {
    let mut h = corpus("tel02r");
    h.set("HORCH_PROJECT_DIR", "/work/alpha");
    h.set("HORCH_WORKSPACE_ID", "w1");
    let out = h.run(&["spawn", "--resume", "rec-o1"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("record rec-o1 is an orchestrator; restart it with horch fleet"),
        "{}",
        stderr(&out)
    );
}

const ROLLUP_ROW_KEYS: [&str; 8] = [
    "cache_hit",
    "cost_per_done",
    "cost_usd",
    "done",
    "key",
    "records",
    "tokens",
    "unpriced_events",
];

pub(crate) fn sorted_keys(object: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = object
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {object}"))
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

fn row_of<'a>(rows: &'a Value, field: &str, name: &str) -> &'a Value {
    rows.as_array()
        .unwrap_or_else(|| panic!("not a list: {rows}"))
        .iter()
        .find(|row| row[field] == name)
        .unwrap_or_else(|| panic!("no row with {field} {name}: {rows}"))
}

fn assert_close(object: &Value, field: &str, want: f64) {
    let got = object[field]
        .as_f64()
        .unwrap_or_else(|| panic!("{field} is not a number: {object}"));
    assert!((got - want).abs() < 1e-9, "{field}: {got}, expected {want}");
}

#[test]
fn spc_05_usage_json_schema() {
    let h = corpus("spc05u");
    let u = json(&h.run(&["usage", "--json", "--by", "plan", "--window", "7d"]));
    assert_usage_report(&u);
    assert_plan_row(row_of(&u["rows"], "key", "golden-prompts-whitespace"));
    assert_orchestrator_live_row(row_of(&u["live"], "kind", "orchestrator"));
    let snap: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/snapshot.json")).unwrap(),
    )
    .unwrap();
    assert_snapshot(&snap);
    assert_project_row(row_of(
        &snap["rollups"]["7d"]["by_project"],
        "key",
        "/work/alpha",
    ));
}

fn assert_usage_report(usage: &Value) {
    assert_eq!(
        sorted_keys(usage),
        [
            "by",
            "generated_at",
            "insights",
            "live",
            "project",
            "records",
            "rows",
            "since",
            "source",
            "total",
            "unpriced",
            "unread",
            "window",
        ]
    );
    assert_eq!(usage["generated_at"], NOW);
    assert_eq!(usage["since"], "2026-09-21T18:00:00Z");
    assert_eq!(usage["window"], "7d");
    assert_eq!(usage["by"], "plan");
    assert_close(&usage["total"], "cost_usd", 0.1459586);
    assert_insights(&usage["insights"]);
}

fn assert_insights(insights: &Value) {
    assert_eq!(
        sorted_keys(insights),
        [
            "cache_hit",
            "idle_spend_share",
            "orchestrator_share",
            "top_plan"
        ]
    );
    assert_eq!(insights["top_plan"], "golden-prompts-whitespace");
    assert_close(insights, "orchestrator_share", 0.067428 / 0.1459586);
}

fn assert_plan_row(row: &Value) {
    assert_eq!(sorted_keys(row), ROLLUP_ROW_KEYS);
    assert_eq!(
        row["tokens"],
        serde_json::json!({
            "input": 400,
            "cache_write_5m": 0,
            "cache_write_1h": 2502,
            "cache_read": 185563,
            "output": 2010,
            "reasoning": 370,
        })
    );
    assert_eq!(row["records"], 2);
    assert_eq!(row["done"], 2);
    assert_eq!(row["unpriced_events"], 0);
    assert_close(row, "cost_usd", 0.0641806 + 0.00768);
    assert_close(row, "cost_per_done", (0.0641806 + 0.00768) / 2.0);
    assert_close(row, "cache_hit", 185563.0 / (185563.0 + 400.0 + 2502.0));
}

fn assert_project_row(row: &Value) {
    assert_eq!(sorted_keys(row), ROLLUP_ROW_KEYS);
    assert_eq!(
        row["tokens"],
        serde_json::json!({
            "input": 577,
            "cache_write_5m": 1900,
            "cache_write_1h": 4502,
            "cache_read": 341563,
            "output": 2705,
            "reasoning": 490,
        })
    );
    assert_eq!(row["records"], 3);
    assert_eq!(row["done"], 2);
    assert_eq!(row["unpriced_events"], 0);
    assert_close(row, "cost_usd", 0.067428 + 0.0641806 + 0.00768);
    assert_close(row, "cost_per_done", (0.0641806 + 0.00768) / 2.0);
    assert_close(
        row,
        "cache_hit",
        341563.0 / (341563.0 + 577.0 + 1900.0 + 4502.0),
    );
}

fn assert_orchestrator_live_row(row: &Value) {
    assert_close(row, "cost_usd", 0.067428);
    let mut row = row.clone();
    row.as_object_mut().unwrap().remove("cost_usd");
    assert_eq!(
        row,
        serde_json::json!({
            "project": "/work/alpha",
            "record_id": "rec-o1",
            "role": "orchestrator",
            "teammate": "orchestrator",
            "via": null,
            "kind": "orchestrator",
            "agent": "claude",
            "model": "claude-opus-5-5",
            "effort": "xhigh",
            "phase": "plan",
            "plan": null,
            "status": "working",
            "task_head": "(orchestrating)",
            "tokens": {
                "input": 177,
                "cache_write_5m": 1900,
                "cache_write_1h": 2000,
                "cache_read": 156000,
                "output": 695,
                "reasoning": 120,
            },
            "rate_tokens_per_min": 0.0,
            "rate_usd_per_hour": 0.0,
            "last_event_at": "2026-09-28T17:10:00Z",
            "idle": true,
            "pool": "claude",
            "pool_state": "exhausted",
        })
    );
}

fn assert_snapshot(snapshot: &Value) {
    assert_eq!(
        sorted_keys(snapshot),
        [
            "collector",
            "generated_at",
            "insights",
            "live",
            "pools",
            "projects",
            "rollups",
            "schema",
            "unread",
        ]
    );
    assert_eq!(snapshot["schema"], 1);
    assert_eq!(snapshot["generated_at"], NOW);
    assert_eq!(sorted_keys(&snapshot["rollups"]), ["5h", "7d", "today"]);
    for window in ["5h", "today", "7d"] {
        assert_eq!(
            sorted_keys(&snapshot["rollups"][window]),
            [
                "by_agent",
                "by_kind",
                "by_phase",
                "by_plan",
                "by_project",
                "by_teammate",
            ],
            "{window}"
        );
    }
}
