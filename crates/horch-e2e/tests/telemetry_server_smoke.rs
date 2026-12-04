#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use horch_e2e::harness::{self, Harness};
use serde_json::Value;

const SESSION: &str = "44444444-4444-4444-8444-444444444444";

struct Collector {
    child: Child,
    state: PathBuf,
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
        Collector {
            child,
            state: h.state.clone(),
        }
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

fn server_file(state: &Path) -> PathBuf {
    state.join("telemetry/server.json")
}

fn served(c: &Collector) -> Value {
    let file = server_file(&c.state);
    harness::wait_for("telemetry/server.json", || {
        let text = std::fs::read_to_string(&file).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    })
}

fn port_of(info: &Value) -> u16 {
    u16::try_from(info["port"].as_u64().unwrap()).unwrap()
}

struct Got {
    status: u16,
    head: String,
    body: String,
}

fn get(port: u16, path: &str, host: &str) -> Got {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let raw = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Got {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        head: head.to_string(),
        body: body.to_string(),
    }
}

fn local(port: u16, path: &str) -> Got {
    get(port, path, &format!("127.0.0.1:{port}"))
}

fn one_session(h: &Harness) {
    let now = horch_core::clock::stamp(horch_core::clock::now());
    let record = serde_json::json!([{
        "record_id": "rec-smoke", "session_id": SESSION, "agent": "claude",
        "tier": "sonnet", "model": "claude-sonnet-5", "phase": "implementation",
        "role": "sonnet-1", "status": "working", "task": "serve the page",
        "history": [{"at": now, "event": "spawned", "text": "serve the page"}],
        "created_at": now, "updated_at": now, "kind": "worker",
        "project": "/work/smoke", "run": "smoke-run",
    }]);
    std::fs::write(h.state.join("-work-smoke.json"), record.to_string()).unwrap();
    let dir = h.home.join(".claude/projects/-work-smoke");
    std::fs::create_dir_all(&dir).unwrap();
    let line = serde_json::json!({
        "type": "assistant", "sessionId": SESSION, "cwd": "/work/smoke",
        "uuid": "u-1", "timestamp": now,
        "message": {"id": "msg_1", "type": "message", "role": "assistant",
            "model": "claude-sonnet-5",
            "content": [{"type": "text", "text": "SENTINEL-CONTENT acct_123 someone@example.com"}],
            "usage": {"input_tokens": 10, "output_tokens": 20}},
    });
    std::fs::write(dir.join(format!("{SESSION}.jsonl")), format!("{line}\n")).unwrap();
}

fn ticked_snapshot(port: u16) -> Value {
    harness::wait_for("a snapshot after 1 tick", || {
        let got = local(port, "/api/snapshot");
        let body: Value = serde_json::from_str(&got.body).ok()?;
        (got.status == 200 && body["server"]["tick_count"].as_u64()? >= 1).then_some(body)
    })
}

fn assert_page(port: u16, token: &str) {
    let page = local(port, "/");
    assert_eq!(page.status, 200, "{}", page.head);
    assert!(page
        .body
        .contains(&format!("<meta name=\"horch-token\" content=\"{token}\">")));
    let csp = page
        .head
        .lines()
        .find(|l| {
            l.to_ascii_lowercase()
                .starts_with("content-security-policy:")
        })
        .expect("a CSP header");
    assert!(!csp.contains("unsafe-inline"), "{csp}");
}

fn assert_snapshot(body: &Value, text: &str) {
    for key in ["snapshot", "overrides", "server", "filter_options"] {
        assert!(body.get(key).is_some(), "{key} in {text}");
    }
    assert_eq!(body["filter_options"]["runs"][0], "smoke-run");
    for secret in ["SENTINEL-CONTENT", "acct_", "someone@example.com"] {
        assert!(!text.contains(secret), "{secret} left the server");
    }
}

#[test]
fn the_collector_serves_the_page_the_assets_and_the_snapshot() {
    let h = Harness::new("tsrv-smoke");
    one_session(&h);
    let mut c = Collector::start(&h);
    let info = served(&c);
    let port = port_of(&info);
    assert_page(port, info["token"].as_str().unwrap());
    let asset = local(port, "/assets/app.js");
    assert_eq!(asset.status, 200);
    assert!(
        asset.head.contains("text/javascript; charset=utf-8"),
        "{}",
        asset.head
    );
    let snap = ticked_snapshot(port);
    assert_snapshot(&snap, &local(port, "/api/snapshot").body);
    assert_eq!(get(port, "/", &format!("evil.example:{port}")).status, 403);
    assert_eq!(local(port, "/assets/../x").status, 404);
    c.terminate();
    assert!(
        !server_file(&h.state).exists(),
        "server.json outlived SIGTERM"
    );
}

#[test]
fn the_collector_skips_a_held_port() {
    let mut h = Harness::new("tsrv-port");
    h.without("HORCH_TELEMETRY_PORT");
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap().port();
    let stale = serde_json::json!({
        "schema": 1, "url": format!("http://127.0.0.1:{taken}/"), "host": "127.0.0.1",
        "port": taken, "pid": 1, "pid_start": null, "token": "0".repeat(32),
        "started_at": "2026-12-01T00:00:00Z",
    });
    std::fs::create_dir_all(h.state.join("telemetry")).unwrap();
    std::fs::write(server_file(&h.state), stale.to_string()).unwrap();
    let c = Collector::start(&h);
    let file = server_file(&h.state);
    let port = harness::wait_for("a new server.json", || {
        let info: Value = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
        let port = port_of(&info);
        (port != taken).then_some(port)
    });
    assert_eq!(local(port, "/").status, 200);
    drop(c);
    drop(held);
}
