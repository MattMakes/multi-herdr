#![cfg(unix)]

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};

use horch_e2e::harness::{self, fixtures, Harness};
use serde_json::Value;

struct Collector {
    child: Child,
    err: PathBuf,
}

impl Collector {
    fn start(h: &Harness) -> Collector {
        let err = h.root.join(format!("collector-{}.err", unique()));
        let child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&err).unwrap())
            .spawn()
            .expect("starting horch telemetry");
        Collector { child, err }
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn stderr(&self) -> String {
        std::fs::read_to_string(&self.err).unwrap_or_default()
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

fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn text(o: &Output) -> String {
    format!("stdout: {}\nstderr: {}", stdout(o), stderr(o))
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set("HORCH_NO_WAKE", "1").set("HORCH_NO_WATCHDOG", "1");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h
}

fn server_info(h: &Harness) -> Value {
    let file = h.state.join("telemetry/server.json");
    harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    })
}

fn served(h: &Harness) -> (Collector, Value) {
    let collector = Collector::start(h);
    let info = server_info(h);
    (collector, info)
}

fn url_of(info: &Value) -> String {
    info["url"].as_str().unwrap().to_string()
}

fn fleet(h: &Harness) -> Output {
    let cwd = h.project.to_string_lossy().into_owned();
    h.run(&["fleet", "opus", "--no-update", "--cwd", &cwd])
}

fn has_line(o: &Output, line: &str) -> bool {
    stdout(o).lines().any(|l| l == line)
}

#[test]
fn a_fleet_prints_the_url_of_the_live_server() {
    let h = world("tst-fleet");
    let (_collector, info) = served(&h);
    let port = info["port"].as_u64().unwrap();
    let out = fleet(&h);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        has_line(&out, &format!("telemetry: http://127.0.0.1:{port}/")),
        "{}",
        text(&out)
    );
    assert_eq!(stdout(&out).matches("telemetry: ").count(), 1);
}

fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn telemetry_url_prints_the_url_or_exits_1_in_each_case_of_no_server() {
    let h = world("tst-url");
    let missing = h.run(&["telemetry", "url"]);
    assert_eq!(missing.status.code(), Some(1), "{}", text(&missing));
    assert!(missing.stdout.is_empty(), "{}", text(&missing));
    let hint = "no live telemetry server; run 'horch telemetry ensure'";
    assert!(stderr(&missing).contains(hint), "{}", text(&missing));

    let (mut collector, info) = served(&h);
    let live = h.run(&["telemetry", "url"]);
    assert_eq!(live.status.code(), Some(0), "{}", text(&live));
    assert_eq!(stdout(&live), format!("{}\n", url_of(&info)));
    assert!(url_of(&info).starts_with("http://127.0.0.1:"));

    collector.terminate();
    let ended = h.run(&["telemetry", "url"]);
    assert_eq!(ended.status.code(), Some(1), "{}", text(&ended));

    let stale = serde_json::json!({
        "schema": 1, "url": url_of(&info), "host": "127.0.0.1", "port": info["port"],
        "pid": dead_pid(), "pid_start": 1, "token": "0".repeat(32),
        "started_at": "2026-12-01T00:00:00Z",
    });
    std::fs::write(h.state.join("telemetry/server.json"), stale.to_string()).unwrap();
    let dead = h.run(&["telemetry", "url"]);
    assert_eq!(dead.status.code(), Some(1), "{}", text(&dead));
    assert!(dead.stdout.is_empty(), "{}", text(&dead));
}

fn fake_browser(h: &mut Harness) -> PathBuf {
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
fn telemetry_open_gives_only_the_browser_the_key_and_prints_the_exact_url() {
    let mut h = world("tst-open");
    let argv = fake_browser(&mut h);
    let (_collector, info) = served(&h);
    let out = h.run(&["telemetry", "open"]);
    assert!(out.status.success(), "{}", text(&out));
    let url = url_of(&info);
    assert_eq!(stdout(&out), format!("{url}\n"));
    let seen = harness::wait_for("the browser argv file", || {
        let seen = std::fs::read_to_string(&argv).ok()?;
        (!seen.is_empty()).then_some(seen)
    });
    let key = seen.trim_end().strip_prefix(&format!("{url}#key="));
    assert!(key.is_some_and(is_page_key), "{seen}");
}

fn is_page_key(key: &str) -> bool {
    key.len() == 96 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn listeners_on(port: u64) -> Vec<String> {
    let out = Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
        .output()
        .expect("running lsof");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

fn second_run(h: &Harness, first: &Collector, info: &Value) {
    let second = h.run(&["telemetry"]);
    assert_eq!(second.status.code(), Some(0), "{}", text(&second));
    let live = format!(
        "telemetry collector is live (pid {}): {}",
        first.pid(),
        url_of(info)
    );
    assert!(has_line(&second, &live), "{}", text(&second));
}

#[test]
fn a_second_collector_prints_the_live_url_and_starts_no_second_server() {
    let h = world("tst-second");
    let (first, info) = served(&h);
    let file = h.state.join("telemetry/server.json");
    let before = std::fs::read_to_string(&file).unwrap();
    second_run(&h, &first, &info);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    let port = info["port"].as_u64().unwrap();
    assert_eq!(listeners_on(port), [first.pid().to_string()]);

    let ensure = h.run(&["telemetry", "ensure"]);
    assert!(
        has_line(&ensure, &format!("telemetry: {}", url_of(&info))),
        "{}",
        text(&ensure)
    );
    let once = h.run(&["telemetry", "collect", "--once"]);
    assert_eq!(once.status.code(), Some(2), "{}", text(&once));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert_eq!(server_info(&h), info, "the first server stays up");
    assert_eq!(listeners_on(port), [first.pid().to_string()]);
}

#[test]
fn a_held_port_leaves_the_collector_ticking_without_a_server() {
    let mut h = world("tst-held");
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    h.set("HORCH_TELEMETRY_PORT", port.to_string());
    let collector = Collector::start(&h);
    harness::wait_for("the warning of a server that did not start", || {
        collector
            .stderr()
            .contains("horch: warning: telemetry HTTP server did not start:")
            .then_some(())
    });
    harness::wait_for("a tick that writes the snapshot", || {
        h.state
            .join("telemetry/snapshot.json")
            .is_file()
            .then_some(())
    });
    assert!(!h.state.join("telemetry/server.json").exists());

    let url = h.run(&["telemetry", "url"]);
    assert_eq!(url.status.code(), Some(1), "{}", text(&url));
    let line = format!(
        "telemetry: http server unavailable (collector pid {})",
        collector.pid()
    );
    let ensure = h.run(&["telemetry", "ensure"]);
    assert!(has_line(&ensure, &line), "{}", text(&ensure));
    let out = fleet(&h);
    assert!(has_line(&out, &line), "{}", text(&out));
    drop(held);
}
