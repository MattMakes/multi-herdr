use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant};

use horch_e2e::harness::{self, copy_tree, fixtures, Harness};
use serde_json::Value;

const NOW: &str = "2026-09-28T18:00:00Z";

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "not JSON ({e}):\nstdout: {}\nstderr: {}",
            stdout(o),
            stderr(o)
        )
    })
}

fn corpus(name: &str) -> Harness {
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

fn warm_quota_fakes(h: &Harness) {
    for fake in ["claude", "codex", "pi", "ollama"] {
        assert!(std::process::Command::new(h.bin.join(fake))
            .arg("warm")
            .status()
            .unwrap()
            .success());
    }
}

fn quota_fixture(name: &str) -> String {
    fixtures()
        .join("quota")
        .join(format!("{name}.json"))
        .to_string_lossy()
        .into_owned()
}

fn ledger_path(h: &Harness, slug: &str) -> PathBuf {
    h.state.join(format!("{slug}.json"))
}

fn stored_records(h: &Harness, slug: &str) -> Option<Vec<Value>> {
    let store = horch_core::execution::store::ExecutionStore::for_project(&h.state, slug);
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
        let until = Instant::now() + Duration::from_secs(15);
        while info.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(unix)]
struct CollectorGuard(PathBuf);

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
fn wait_started(h: &Harness) {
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
    let teammates = h.root.join("teammates");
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

fn sorted_keys(object: &Value) -> Vec<&str> {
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

#[test]
fn spc_05_quota_json_schema() {
    let mut h = corpus("spc05q");
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-exhausted"));
    let q = json(&h.run(&["quota", "--json"]));
    assert_eq!(sorted_keys(&q), ["pools", "schema", "written_at"]);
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

fn gated(name: &str, fixture: &str) -> Harness {
    let mut h = corpus(name);
    h.set("HORCH_QUOTA_FILE", quota_fixture(fixture));
    h.set("HORCH_PROJECT_DIR", "/work/alpha");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h
}

#[test]
fn bal_04_gate_before_side_effects() {
    let h = gated("bal04", "all-exhausted");
    let ledger = ledger_path(&h, "-work-alpha");
    let before = std::fs::read(&ledger).unwrap();
    let stored = stored_records(&h, "-work-alpha");
    let out = h.run(&["spawn", "opus", "--from-pane", "w1:p1"]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with("REFUSED: opus cannot start."),
        "{}",
        stdout(&out)
    );
    assert_eq!(
        std::fs::read(&ledger).unwrap(),
        before,
        "ledger byte-identical"
    );
    assert_eq!(
        stored_records(&h, "-work-alpha"),
        stored,
        "session records unchanged"
    );
    assert!(
        !h.calls_of("herdr").iter().any(|c| c["argv"][1] == "split"),
        "no pane split"
    );
    assert!(!h
        .state
        .join("herdr-orchestration-w1")
        .join("opus-1.brief.json")
        .exists());
}

#[test]
fn bal_04_exit_code_3() {
    let h = gated("bal04b", "all-exhausted");
    assert_eq!(h.run(&["route", "opus"]).status.code(), Some(3));
    let mut forced = gated("bal04c", "all-exhausted");
    forced.set("HORCH_BALANCE", "advise");
    assert_eq!(
        forced.run(&["route", "opus"]).status.code(),
        Some(0),
        "advise never refuses"
    );
    let out = h.run(&[
        "spawn",
        "opus",
        "--from-pane",
        "w1:p1",
        "--force",
        "--no-tile",
    ]);
    assert!(out.status.success(), "--force spawns: {}", stderr(&out));
    assert!(
        stdout(&out).starts_with("NOTE: claude pool exhausted"),
        "{}",
        stdout(&out)
    );
}

fn records(h: &Harness) -> Vec<Value> {
    stored_records(h, "-work-alpha").unwrap()
}

#[test]
fn bal_05_substituted_record_fields() {
    let h = gated("bal05", "claude-exhausted-codex-ok");
    let out = h.run(&["spawn", "researcher", "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let first = stdout(&out).lines().next().unwrap().to_string();
    assert_eq!(
        first,
        "SUBSTITUTED: researcher runs on codex-sol. Reason: claude 7d 100%, resets 2026-10-02T14:00Z."
    );
    let r = records(&h)
        .into_iter()
        .find(|r| r["tier"] == "researcher")
        .unwrap();
    assert_eq!(r["agent"], "codex");
    assert_eq!(r["model"], "gpt-6.2-sol");
    assert_eq!(r["via"], "codex-sol");
    assert_eq!(
        r["substitution_reason"],
        "claude 7d 100%, resets 2026-10-02T14:00Z"
    );
    assert_eq!(
        r["role"], "researcher-1",
        "the role keeps the original's name"
    );
    let brief: Value = serde_json::from_str(
        &std::fs::read_to_string(
            h.state
                .join("herdr-orchestration-w1/researcher-1.brief.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(brief["resolved"]["agent"], "codex");
    assert_eq!(
        brief["resolved"]["phase"], "research",
        "the persona's phase stays"
    );
}

#[test]
fn bal_05_resume_uses_via() {
    let mut h = gated("bal05r", "claude-exhausted-codex-ok");
    assert!(h
        .run(&["spawn", "researcher", "--from-pane", "w1:p1", "--no-tile"])
        .status
        .success());
    let r = records(&h)
        .into_iter()
        .find(|r| r["tier"] == "researcher")
        .unwrap();
    let id = r["record_id"].as_str().unwrap().to_string();
    assert!(h
        .run(&[
            "ledger",
            "legacy",
            "set-session",
            &id,
            "01d0e61c-d73e-74a3-837c-b5aade8b1c38"
        ])
        .status
        .success());
    assert!(h
        .run(&["ledger", "legacy", "done", &id, "finished"])
        .status
        .success());
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-ok"));
    let out = h.run(&[
        "spawn",
        "--resume",
        &id,
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--role",
        "researcher-9",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        !stdout(&out).contains("SUBSTITUTED"),
        "a resume is not gated"
    );
    let brief: Value = serde_json::from_str(
        &std::fs::read_to_string(
            h.state
                .join("herdr-orchestration-w1/researcher-9.brief.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(brief["resolved"]["agent"], "codex");
    assert_eq!(brief["resume"], true);
}

#[test]
fn bal_06_route_matches_gate() {
    for fixture in [
        "all-ok",
        "all-exhausted",
        "claude-exhausted-codex-ok",
        "claude-tight-codex-ok",
        "claude-tight-codex-close",
        "claude-unknown-codex-ok",
        "claude-refused",
    ] {
        for teammate in ["opus", "sonnet", "codex-sol"] {
            let h = gated(&format!("bal06-{fixture}-{teammate}"), fixture);
            let route = h.run(&["route", teammate, "--json"]);
            let r = json(&route);
            let spawn = h.run(&["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"]);
            let gate_line = stdout(&spawn)
                .lines()
                .next()
                .filter(|l| {
                    l.starts_with("NOTE:")
                        || l.starts_with("SUBSTITUTED:")
                        || l.starts_with("REFUSED:")
                })
                .map(str::to_owned);
            assert_eq!(
                r["line"].as_str().map(str::to_owned),
                gate_line,
                "{fixture} {teammate}"
            );
            assert_eq!(
                route.status.code() == Some(3),
                spawn.status.code() == Some(3),
                "{fixture} {teammate}"
            );
        }
    }
}

fn bal_08_fleet_auto_choice(fixture: &str, flavor: &str, kind: &str) {
    let mut h = Harness::new(&format!("bal08-{fixture}"));
    h.set("HORCH_QUOTA_FILE", quota_fixture(fixture));
    h.set("HORCH_NOW", NOW);
    let project = h.project.to_string_lossy().into_owned();
    let out = h.run(&["fleet", "auto", "--cwd", &project]);
    assert!(out.status.success(), "{}", stderr(&out));
    let line = stdout(&out)
        .lines()
        .find(|l| l.starts_with("fleet: auto chose"))
        .unwrap()
        .to_string();
    assert!(
        line.starts_with(&format!("fleet: auto chose {flavor} - claude ")),
        "{fixture}: {line}"
    );
    assert!(line.contains(", codex "), "{line}");
    let ran = h
        .calls_of("herdr")
        .into_iter()
        .find(|c| c["argv"][1] == "run")
        .unwrap();
    assert!(
        ran["ran"].as_str().unwrap().contains(kind),
        "{fixture}: {ran}"
    );
}

#[test]
fn bal_08_fleet_auto_choice_all_ok() {
    bal_08_fleet_auto_choice("all-ok", "opus", "fleet-orchestrator");
}

#[test]
fn bal_08_fleet_auto_choice_claude_exhausted_codex_ok() {
    bal_08_fleet_auto_choice(
        "claude-exhausted-codex-ok",
        "sol",
        "fleet-codex-orchestrator",
    );
}

#[test]
fn bal_08_fleet_auto_choice_claude_unknown_codex_ok() {
    bal_08_fleet_auto_choice("claude-unknown-codex-ok", "sol", "fleet-codex-orchestrator");
}

#[test]
fn bal_08_fleet_auto_choice_all_exhausted() {
    bal_08_fleet_auto_choice("all-exhausted", "opus", "fleet-orchestrator");
}
