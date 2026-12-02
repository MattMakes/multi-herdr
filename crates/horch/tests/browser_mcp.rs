#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const WS_PATH: &str = "/devtools/browser/mcp-test";
const WAIT: Duration = Duration::from_secs(30);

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
                answer_version(stream.unwrap(), port);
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

    fn answers_version(&self) -> bool {
        let Ok(mut stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)) else {
            return false;
        };
        let _ = stream.write_all(b"GET /json/version HTTP/1.1\r\nHost: x\r\n\r\n");
        let mut body = String::new();
        let _ = stream.read_to_string(&mut body);
        body.contains(&self.ws_url())
    }
}

impl Drop for MockChrome {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        self.thread.take().unwrap().join().unwrap();
    }
}

fn answer_version(mut stream: TcpStream, port: u16) {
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
    if !head.starts_with(b"GET /json/version ") {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let body = format!(r#"{{"webSocketDebuggerUrl":"ws://127.0.0.1:{port}{WS_PATH}"}}"#);
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

    fn with_chrome(chrome: &MockChrome) -> World {
        let world = World::new();
        let profile = world.browser().join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("DevToolsActivePort"),
            format!("{}\n{WS_PATH}", chrome.port),
        )
        .unwrap();
        world.fake_npx();
        world
    }

    fn browser(&self) -> PathBuf {
        self.root.join("state/browser")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn fake_npx(&self) {
        let path = self.file("fake-npx");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{args}'\n\
             while IFS= read -r line; do\n\
             printf '%s\\n' \"$line\" >> '{seen}'\n\
             id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\([0-9][0-9]*\\).*/\\1/p')\n\
             [ -n \"$id\" ] && printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"pid\":%s}}}}\\n' \"$id\" \"$$\"\n\
             done\necho eof > '{eof}'\n",
            args = self.file("args").display(),
            seen = self.file("seen").display(),
            eof = self.file("eof").display(),
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, server: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_horch"));
        command
            .args(["browser", "mcp", server])
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.db"))
            .env("HORCH_PROJECT_DIR", &self.root)
            .env("HORCH_CHROME_BIN", self.root.join("no-chrome"))
            .env("HORCH_BROWSER_MCP_NPX", self.file("fake-npx"))
            .env("HORCH_BROWSER_IDLE_TIMEOUT_SECS", "3600")
            .env("HORCH_NOW", "2026-12-01T10:00:00Z")
            .env("HORCH_NO_WATCHDOG", "1");
        command
    }

    fn wrapper(&self, server: &str) -> Wrapper {
        let mut child = self
            .command(server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let lines = read_lines(child.stdout.take().unwrap());
        Wrapper {
            child,
            stdin,
            lines,
        }
    }

    fn child_args(&self) -> Vec<String> {
        let raw = std::fs::read_to_string(self.file("args")).unwrap();
        raw.lines().map(str::to_string).collect()
    }

    fn seen(&self) -> Vec<Value> {
        let raw = std::fs::read_to_string(self.file("seen")).unwrap_or_default();
        raw.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn read_pid(&self, file: &str, pointer: &str) -> Option<i32> {
        let raw = std::fs::read(self.browser().join(file)).ok()?;
        let value: Value = serde_json::from_slice(&raw).ok()?;
        i32::try_from(value.pointer(pointer)?.as_i64()?).ok()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let owner = self.read_pid("supervisor.lock/owner", "/pid");
        let starting = self.read_pid("state.json", "/supervisor/pid");
        for pid in [owner, starting].into_iter().flatten() {
            // SAFETY: killpg takes plain integers; the group is a detached process of this test.
            unsafe { libc::killpg(pid, libc::SIGKILL) };
        }
    }
}

fn read_lines(stdout: std::process::ChildStdout) -> Receiver<String> {
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { return };
            if send.send(line).is_err() {
                return;
            }
        }
    });
    lines
}

struct Wrapper {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Wrapper {
    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn recv(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(WAIT)
            .expect("a reply from horch browser mcp");
        serde_json::from_str(&line).unwrap()
    }

    fn close_stdin(&mut self) -> ExitStatus {
        self.stdin.take();
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            if Instant::now() > deadline {
                let _ = self.child.kill();
                panic!("horch browser mcp did not exit after stdin EOF");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn no_more_output(&self) -> bool {
        self.lines.recv_timeout(WAIT) == Err(RecvTimeoutError::Disconnected)
    }
}

fn request(id: u64, method: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": {}})
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn launch_args(server: &str) -> (MockChrome, World, Vec<String>) {
    let chrome = MockChrome::start();
    let world = World::with_chrome(&chrome);
    let mut wrapper = world.wrapper(server);
    wrapper.send(&request(1, "initialize"));
    wrapper.recv();
    assert!(wrapper.close_stdin().success());
    let args = world.child_args();
    (chrome, world, args)
}

#[test]
fn unknown_server_exits_2() {
    let world = World::new();
    let out = world.command("firefox-mcp").output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("invalid value 'firefox-mcp'"), "{stderr}");
    assert!(!world.file("args").exists());
}

#[test]
fn playwright_child_gets_cdp_endpoint_and_isolated() {
    let (chrome, _world, args) = launch_args("playwright");
    assert_eq!(
        args,
        [
            "-y",
            "@playwright/mcp@latest",
            "--cdp-endpoint",
            &chrome.ws_url(),
            "--isolated"
        ]
    );
}

#[test]
fn chrome_devtools_child_gets_ws_endpoint() {
    let (chrome, _world, args) = launch_args("chrome-devtools");
    assert_eq!(
        args,
        [
            "-y",
            "chrome-devtools-mcp@latest",
            "--wsEndpoint",
            &chrome.ws_url()
        ]
    );
}

fn handshake_and_calls(wrapper: &mut Wrapper) -> Vec<Value> {
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "browser_navigate", "arguments": {"url": "about:blank"}}});
    let mut sent = vec![request(1, "initialize")];
    wrapper.send(&sent[0]);
    assert_eq!(wrapper.recv()["id"], 1);
    for message in [initialized, request(2, "tools/list"), call] {
        wrapper.send(&message);
        sent.push(message);
    }
    assert_eq!(wrapper.recv()["id"], 2);
    assert_eq!(wrapper.recv()["id"], 3);
    sent
}

#[test]
fn json_rpc_frames_pass_both_ways() {
    let chrome = MockChrome::start();
    let world = World::with_chrome(&chrome);
    let mut wrapper = world.wrapper("playwright");
    let sent = handshake_and_calls(&mut wrapper);
    assert!(wrapper.close_stdin().success());
    assert!(wrapper.no_more_output());
    assert_eq!(world.seen(), sent);
}

#[test]
fn stdin_eof_ends_the_child_and_keeps_chrome() {
    let chrome = MockChrome::start();
    let world = World::with_chrome(&chrome);
    let mut wrapper = world.wrapper("chrome-devtools");
    wrapper.send(&request(1, "initialize"));
    let child_pid = i32::try_from(wrapper.recv()["result"]["pid"].as_i64().unwrap()).unwrap();
    assert!(wrapper.close_stdin().success());
    assert!(
        world.file("eof").exists(),
        "the child did not see stdin EOF"
    );
    assert!(!alive(child_pid), "the child MCP server still runs");
    assert!(world.browser().join("profile/DevToolsActivePort").exists());
    assert!(chrome.answers_version());
}
