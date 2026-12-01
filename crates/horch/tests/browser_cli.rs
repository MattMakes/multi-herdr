#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::Value;

const WS_PATH: &str = "/devtools/browser/cli-test";

struct MockChrome {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MockChrome {
    fn start() -> MockChrome {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                answer(stream.unwrap(), port);
            }
        });
        MockChrome {
            port,
            stop,
            thread: Some(thread),
        }
    }

    fn ws_url(&self) -> String {
        format!("ws://127.0.0.1:{}{WS_PATH}", self.port)
    }
}

impl Drop for MockChrome {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        self.thread.take().unwrap().join().unwrap();
    }
}

fn answer(mut stream: TcpStream, port: u16) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let body = if head.starts_with(b"GET /json/version ") {
        format!(r#"{{"webSocketDebuggerUrl":"ws://127.0.0.1:{port}{WS_PATH}"}}"#)
    } else {
        r#"[{"type":"page","url":"about:blank"}]"#.to_string()
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        World { _tmp: tmp, root }
    }

    fn browser(&self) -> PathBuf {
        self.root.join("state/browser")
    }

    fn horch(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .arg("browser")
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.db"))
            .env("HORCH_PROJECT_DIR", &self.root)
            .env("HORCH_CHROME_BIN", self.root.join("fake-chrome"))
            .env("HORCH_NOW", "2026-12-01T10:00:00Z")
            .env("HORCH_NO_WATCHDOG", "1")
            .output()
            .unwrap()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let out = self.horch(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.stdout(args)).unwrap()
    }

    fn fake_chrome(&self, body: &str) {
        let path = self.root.join("fake-chrome");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn fake_chrome_for(&self, chrome: &MockChrome) {
        let profile = self.browser().join("profile");
        self.fake_chrome(&format!(
            "echo run >> '{runs}'\necho starting >&2\nmkdir -p '{profile}'\n\
             printf '%s\\n%s' '{port}' '{WS_PATH}' > '{profile}/DevToolsActivePort.part'\n\
             mv '{profile}/DevToolsActivePort.part' '{profile}/DevToolsActivePort'\n\
             exec sleep 60",
            runs = self.root.join("runs").display(),
            profile = profile.display(),
            port = chrome.port,
        ));
    }

    fn runs(&self) -> usize {
        std::fs::read_to_string(self.root.join("runs"))
            .unwrap()
            .lines()
            .count()
    }

    fn recorded_pid(&self) -> Option<i32> {
        let raw = std::fs::read(self.browser().join("state.json")).ok()?;
        let state: Value = serde_json::from_slice(&raw).ok()?;
        i32::try_from(state["pid"].as_i64()?).ok()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(pid) = self.recorded_pid() {
            // SAFETY: kill takes plain integers; the pid is the detached fake Chrome of this test.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

#[test]
fn endpoint_starts_one_detached_chrome_and_prints_its_url() {
    let w = World::new();
    let chrome = MockChrome::start();
    w.fake_chrome_for(&chrome);

    let first = w.stdout(&["endpoint"]);
    let second = w.stdout(&["endpoint"]);

    assert_eq!(first, format!("{}\n", chrome.ws_url()));
    assert_eq!(second, first);
    assert_eq!(w.runs(), 1);
    let pid = w.recorded_pid().unwrap();
    // SAFETY: getpgid takes a plain integer and touches no memory.
    assert_eq!(unsafe { libc::getpgid(pid) }, pid, "its own process group");
    let log = std::fs::read_to_string(w.browser().join("chrome.log")).unwrap();
    assert_eq!(log, "starting\n");
    let activity = std::fs::read_to_string(w.browser().join("activity")).unwrap();
    assert_eq!(activity.trim(), "2026-12-01T10:00:00Z");
    assert!(!w.browser().join("start.lock").exists());
}

#[test]
fn endpoint_json_names_the_chrome() {
    let w = World::new();
    let chrome = MockChrome::start();
    w.fake_chrome_for(&chrome);

    let found = w.json(&["endpoint", "--json", "--idle-timeout", "42"]);

    assert_eq!(found["ws_url"], chrome.ws_url());
    assert_eq!(found["port"], chrome.port);
    assert_eq!(found["launched"], true);
    assert_eq!(found["pid"].as_i64(), w.recorded_pid().map(i64::from));
    let status = w.json(&["status", "--json"]);
    assert_eq!(status["idle_timeout_secs"], 42);
}

#[test]
fn endpoint_fails_with_the_log_when_chrome_exits() {
    let w = World::new();
    w.fake_chrome("exit 3");
    let out = w.horch(&["endpoint"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("code 3") && stderr.contains("chrome.log"),
        "{stderr}"
    );
}

#[test]
fn endpoint_fails_when_the_chrome_binary_is_missing() {
    let w = World::new();
    let out = w.horch(&["endpoint", "--chrome", "/nowhere/chrome"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("/nowhere/chrome"), "{stderr}");
}

#[test]
fn status_of_a_stopped_chrome_is_read_only() {
    let w = World::new();
    w.fake_chrome("echo run >> \"$0.ran\"");

    let text = w.stdout(&["status"]);
    let json = w.json(&["status", "--json"]);

    assert!(text.starts_with("shared Chrome: stopped\n"), "{text}");
    assert_eq!(json["running"], false);
    for key in ["pid", "ws_url", "pages", "contexts", "supervisor"] {
        assert_eq!(json[key], Value::Null, "{key}");
    }
    assert_eq!(json["guard"]["limit"], 3);
    assert!(!w.browser().exists(), "status creates no browser state");
    assert!(!w.root.join("fake-chrome.ran").exists());
}

#[test]
fn status_of_a_running_chrome_shows_its_addresses() {
    let w = World::new();
    let chrome = MockChrome::start();
    w.fake_chrome_for(&chrome);
    w.stdout(&["endpoint"]);

    let text = w.stdout(&["status"]);
    let json = w.json(&["status", "--json"]);

    let pid = w.recorded_pid().unwrap();
    assert!(text.starts_with("shared Chrome: running\n"), "{text}");
    assert!(text.contains(&format!("{pid} (alive)")), "{text}");
    assert!(text.contains(&chrome.ws_url()), "{text}");
    assert_eq!(json["running"], true);
    assert_eq!(json["pid_alive"], true);
    assert_eq!(json["pages"], 1);
    assert_eq!(
        json["http_url"],
        format!("http://127.0.0.1:{}", chrome.port)
    );
    assert!(!w.browser().join("start.lock").exists());
    assert_eq!(w.runs(), 1);
}
