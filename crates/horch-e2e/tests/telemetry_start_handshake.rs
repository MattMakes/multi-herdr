#![cfg(unix)]

use std::path::Path;
use std::process::Output;
use std::time::{Duration, Instant, SystemTime};

use horch_e2e::harness::{self, Harness};
use serde_json::Value;

const SESSION: &str = "33333333-3333-4333-8333-333333333333";

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn prefixed_herdr(h: &mut Harness, prefix: &str) {
    let real = h.bin.join("herdr");
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = warm ]; then exit 0; fi\n\
         if [ \"$1\" = pane ] && [ \"$2\" = run ]; then\n\
         \x20 exec '{}' pane run \"$3\" \"{prefix} $4\"\n\
         fi\n\
         exec '{}' \"$@\"\n",
        real.display(),
        real.display()
    );
    let path = h.write_warmed("prefixed-herdr", script.as_bytes());
    h.set("HORCH_HERDR_BIN", path.to_string_lossy());
}

fn one_session(h: &Harness) {
    let now = horch_core::clock::stamp(horch_core::clock::now());
    let record = serde_json::json!([{
        "record_id": "rec-slow", "session_id": SESSION, "agent": "claude",
        "tier": "worker", "model": "claude-sonnet-5", "phase": "implementation",
        "role": "sonnet-1", "status": "working", "task": "slow start",
        "history": [{"at": now, "event": "spawned", "text": "slow start"}],
        "created_at": now, "updated_at": now, "kind": "worker",
        "project": "/work/slow",
    }]);
    std::fs::write(h.state.join("-work-slow.json"), record.to_string()).unwrap();
    let dir = h.home.join(".claude/projects/-work-slow");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{SESSION}.jsonl")), response("msg_early")).unwrap();
}

fn response(id: &str) -> String {
    let now = horch_core::clock::stamp(horch_core::clock::now());
    let line = serde_json::json!({
        "type": "assistant", "sessionId": SESSION, "cwd": "/work/slow",
        "uuid": format!("u-{id}"), "timestamp": now,
        "message": {"id": id, "type": "message", "role": "assistant",
            "model": "claude-sonnet-5", "content": [],
            "usage": {"input_tokens": 10, "output_tokens": 20}},
    });
    format!("{line}\n")
}

fn stored(h: &Harness) -> Vec<String> {
    horch_core::telemetry::store::read_all(&h.state.join("telemetry"))
        .into_iter()
        .map(|e| e.event_id)
        .collect()
}

struct CollectorGuard(std::path::PathBuf);

impl Drop for CollectorGuard {
    fn drop(&mut self) {
        let until = Instant::now() + harness::DEADLINE;
        while self.0.join("telemetry/start.json").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        if let Some((pid, start)) = collector(&self.0) {
            horch_core::procid::signal_same(pid, start, libc::SIGTERM);
        }
    }
}

fn collector(state: &Path) -> Option<(u32, u64)> {
    let text = std::fs::read_to_string(state.join("telemetry/collector.json")).ok()?;
    let record: Value = serde_json::from_str(&text).ok()?;
    let pid = u32::try_from(record["pid"].as_u64()?).ok()?;
    Some((pid, record["pid_start"].as_u64()?))
}

fn wait_started(h: &Harness) {
    let start = h.state.join("telemetry/start.json");
    harness::wait_for_or(
        "the started collector to hold the lock",
        || {
            let (pid, since) = collector(&h.state)?;
            let live = horch_core::procid::alive(pid, Some(since));
            (live && !start.exists()).then_some(())
        },
        || format!("start.json: {:?}", std::fs::read_to_string(&start).ok()),
    );
}

#[test]
fn spc_03_a_slow_collector_start_loses_no_event() {
    let mut h = Harness::new("tstart-slow");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    one_session(&h);
    prefixed_herdr(&mut h, "/bin/sleep 8;");
    let _guard = CollectorGuard(h.state.clone());

    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("telemetry collector starting"),
        "{}",
        text(&out)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l == "telemetry: starting (run 'horch telemetry url' once ready)"),
        "{}",
        text(&out)
    );
    let transcript = h
        .home
        .join(format!(".claude/projects/-work-slow/{SESSION}.jsonl"));
    let mut lines = std::fs::read_to_string(&transcript).unwrap();
    lines.push_str(&response("msg_late"));
    std::fs::write(&transcript, lines).unwrap();
    let again = h.run(&["telemetry", "ensure"]);
    assert!(again.status.success(), "{}", text(&again));
    let says = String::from_utf8_lossy(&again.stdout);
    assert!(
        says.contains("telemetry collector is starting") || says.contains("is live"),
        "{}",
        text(&again)
    );

    wait_started(&h);
    harness::wait_for_or(
        "both events in the store",
        || {
            let ids = stored(&h);
            (ids.contains(&"msg_early".to_string()) && ids.contains(&"msg_late".to_string()))
                .then_some(())
        },
        || format!("{:?}", stored(&h)),
    );
    let creates = h
        .calls_of("herdr")
        .into_iter()
        .filter(|c| c["argv"][1] == "create")
        .count();
    assert_eq!(creates, 1, "1 start, never a second one");
}

#[test]
fn spc_03_a_start_that_never_runs_is_reported_and_retried() {
    let mut h = Harness::new("tstart-dead");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    let real = h.bin.join("herdr");
    prefixed_herdr(&mut h, "exit 3;");
    let _guard = CollectorGuard(h.state.clone());

    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}", text(&out));
    let request = h.state.join("telemetry/start.json");
    assert!(request.is_file(), "the start is recorded");
    let again = h.run(&["telemetry", "ensure"]);
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("telemetry collector is starting"),
        "{}",
        text(&again)
    );

    let file = std::fs::File::options().write(true).open(&request).unwrap();
    let old = horch_core::telemetry::start::UNSEEN_AFTER + Duration::from_secs(60);
    file.set_modified(SystemTime::now() - old).unwrap();
    drop(file);
    h.set("HORCH_HERDR_BIN", real.to_string_lossy());
    let retry = h.run(&["telemetry", "ensure"]);
    assert!(retry.status.success(), "{}", text(&retry));
    let err = String::from_utf8_lossy(&retry.stderr);
    assert!(
        err.contains("failed: no collector process started in pane w1:p1"),
        "{}",
        text(&retry)
    );
    assert!(err.contains("starting it again"), "{}", text(&retry));

    wait_started(&h);
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(h.state.join("telemetry/collector.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        info["pane_id"], "w1:p1",
        "the failed start's workspace is reused"
    );
}

fn failed_start(h: &Harness, age: Duration, marker_pid: Option<u32>) {
    use horch_core::telemetry::start;
    let request = start::Request {
        id: "q1".into(),
        requested_at: "2026-10-30T05:00:00Z".into(),
        workspace_id: "w9".into(),
        pane_id: "w9:p1".into(),
        herdr: h.bin.join("herdr"),
        backend: Default::default(),
    };
    start::record(&h.state, &request).unwrap();
    let file = std::fs::File::options()
        .write(true)
        .open(start::request_path(&h.state))
        .unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
    if let Some(pid) = marker_pid {
        let marker = start::Marker {
            id: "q1".into(),
            pid,
            pid_start: Some(1),
            started_at: "2026-10-30T05:00:01Z".into(),
        };
        std::fs::write(
            start::marker_path(&h.state),
            serde_json::to_vec(&marker).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn spc_03_quota_reports_a_failed_collector_start() {
    let h = Harness::new("tstart-quota");
    let bound = horch_core::telemetry::start::UNSEEN_AFTER;

    failed_start(&h, Duration::ZERO, None);
    let young = h.run(&["quota"]);
    assert!(young.status.success(), "{}", text(&young));
    assert!(
        !String::from_utf8_lossy(&young.stderr).contains("failed"),
        "a start in progress is no failure: {}",
        text(&young)
    );

    failed_start(&h, bound + Duration::from_secs(60), None);
    let unseen = h.run(&["quota", "--json"]);
    assert!(unseen.status.success(), "{}", text(&unseen));
    let err = String::from_utf8_lossy(&unseen.stderr);
    assert!(
        err.contains("the telemetry collector start in workspace w9 failed: no collector process started in pane w9:p1"),
        "{}",
        text(&unseen)
    );
    serde_json::from_slice::<Value>(&unseen.stdout).expect("stdout is still JSON");

    let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    failed_start(&h, Duration::ZERO, Some(dead));
    let ended = h.run(&["quota"]);
    assert!(ended.status.success(), "{}", text(&ended));
    assert!(
        String::from_utf8_lossy(&ended.stderr).contains(&format!(
            "collector pid {dead} ended before it took the lock"
        )),
        "{}",
        text(&ended)
    );
}

struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let pid = self.0.id();
        if let Some(started) = horch_core::procid::start_time(pid) {
            horch_core::procid::signal_same(pid, started, libc::SIGTERM);
        }
        let _ = self.0.wait();
    }
}

fn run_collector(h: &Harness) -> (Running, String) {
    let child = h
        .horch(&["telemetry"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("starting horch telemetry");
    let running = Running(child);
    let file = h.state.join("telemetry/server.json");
    let url = harness::wait_for("telemetry/server.json", || {
        let info: Value = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
        info["url"].as_str().map(str::to_string)
    });
    (running, url)
}

fn fake_browser(h: &mut Harness) -> std::path::PathBuf {
    let argv = h.root.join("browser-argv");
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = warm ]; then exit 0; fi\n\
         printf '%s\\n' \"$@\" > '{}'\n",
        argv.display()
    );
    let path = h.write_warmed("fake-browser", script.as_bytes());
    h.set("HORCH_BROWSER_BIN", path.to_string_lossy());
    argv
}

#[test]
fn telemetry_url_exits_1_without_a_server_and_0_with_one() {
    let h = Harness::new("tstart-url");
    let none = h.run(&["telemetry", "url"]);
    assert_eq!(none.status.code(), Some(1), "{}", text(&none));
    assert!(none.stdout.is_empty(), "{}", text(&none));
    assert!(
        String::from_utf8_lossy(&none.stderr)
            .contains("no live telemetry server; run 'horch telemetry ensure'"),
        "{}",
        text(&none)
    );

    let (_collector, url) = run_collector(&h);
    let some = h.run(&["telemetry", "url"]);
    assert_eq!(some.status.code(), Some(0), "{}", text(&some));
    assert_eq!(String::from_utf8_lossy(&some.stdout), format!("{url}\n"));
}

fn is_page_key(key: &str) -> bool {
    key.len() == 96 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

#[test]
fn telemetry_open_passes_the_exact_url_with_a_key_to_the_browser() {
    let mut h = Harness::new("tstart-open");
    let argv = fake_browser(&mut h);
    let (_collector, url) = run_collector(&h);
    let out = h.run(&["telemetry", "open"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{url}\n"));
    let seen = std::fs::read_to_string(&argv).unwrap();
    let key = seen.trim_end().strip_prefix(&format!("{url}#key="));
    assert!(key.is_some_and(is_page_key), "{seen}");
}

#[test]
fn telemetry_ensure_prints_the_url_of_a_live_server() {
    let h = Harness::new("tstart-live");
    let (_collector, url) = run_collector(&h);
    let out = h.run(&["telemetry", "ensure"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l == format!("telemetry: {url}")),
        "{}",
        text(&out)
    );
}
