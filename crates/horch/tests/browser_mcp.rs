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
const WAIT: Duration = Duration::from_secs(120);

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
        std::fs::create_dir_all(world.browser().join("profile")).unwrap();
        world.point_at(chrome);
        world.fake_npx();
        world
    }

    fn point_at(&self, chrome: &MockChrome) {
        let port_file = self.browser().join("profile/DevToolsActivePort");
        let staged = port_file.with_extension("staged");
        std::fs::write(&staged, format!("{}\n{WS_PATH}", chrome.port)).unwrap();
        std::fs::rename(&staged, &port_file).unwrap();
    }

    fn browser(&self) -> PathBuf {
        self.root.join("state/browser/local")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn fake_npx(&self) {
        let path = self.file("fake-npx");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{args}'\n\
             pwd > '{folder}'\nprintf '%s\\n' \"$HORCH_MCP_DIR\" > '{server_folder}'\n\
             while IFS= read -r line; do\n\
             printf '%s\\n' \"$line\" >> '{seen}'\n\
             [ -e '{mute}' ] && continue\n\
             id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\([0-9][0-9]*\\).*/\\1/p')\n\
             [ -n \"$id\" ] && printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"pid\":%s}}}}\\n' \"$id\" \"$$\"\n\
             done\necho eof > '{eof}'\n",
            args = self.file("args").display(),
            folder = self.file("npx-folder").display(),
            server_folder = self.file("server-folder").display(),
            seen = self.file("seen").display(),
            mute = self.file("mute").display(),
            eof = self.file("eof").display(),
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, server: &str) -> Command {
        self.horch(&["mcp", server])
    }

    fn horch(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_horch"));
        command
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
            .env("HORCH_BROWSER_CHROME", self.root.join("no-chrome"))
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

    fn served_url(&self) -> String {
        let args = self.child_args();
        let mut words = args.last().unwrap().split(' ');
        words.find(|word| *word == "--cdp-endpoint").unwrap();
        words.next().unwrap().to_string()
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

fn assert_child(server: &str, package: &str, run: &str) {
    let (chrome, world, args) = launch_args(server);
    let folder = world.file("data/horch/npx");
    let run = run.replace("WS_URL", &chrome.ws_url());
    assert_eq!(
        args,
        [
            "-y".to_string(),
            format!("--prefix={}", folder.display()),
            format!("--package={package}"),
            "-c".to_string(),
            format!("cd \"$HORCH_MCP_DIR\" && exec {run}"),
        ]
    );
    let read = |name: &str| std::fs::read_to_string(world.file(name)).unwrap();
    assert_eq!(read("npx-folder").trim(), folder.to_string_lossy());
    assert_eq!(read("server-folder").trim(), world.root.to_string_lossy());
}

#[test]
fn playwright_child_gets_cdp_endpoint_and_isolated() {
    assert_child(
        "playwright",
        "@playwright/mcp@0.0.88",
        "playwright-mcp --cdp-endpoint WS_URL --isolated",
    );
}

#[test]
fn chrome_devtools_child_gets_a_url_that_reaches_chrome_through_horch() {
    let (chrome, _world, args) = launch_args("chrome-devtools");
    let script = args.last().unwrap();
    let url = script
        .strip_prefix("cd \"$HORCH_MCP_DIR\" && exec chrome-devtools-mcp --wsEndpoint ")
        .unwrap_or_else(|| panic!("{script}"));
    assert_eq!(args[2], "--package=chrome-devtools-mcp@1.17.0");
    assert!(url.starts_with("ws://127.0.0.1:"), "{url}");
    assert!(url.ends_with(WS_PATH), "{url}");
    assert_ne!(url, chrome.ws_url());
}

fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
}

struct Registry {
    url: String,
    asked: Receiver<()>,
}

impl Registry {
    fn start() -> Registry {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (send, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let _ = send.send(());
                refuse(stream);
            }
        });
        Registry { url, asked }
    }

    fn is_asked_within(&self, wait: Duration) -> bool {
        self.asked.recv_timeout(wait).is_ok()
    }

    fn npmrc(&self) -> String {
        format!("registry={}\nfetch-retries=0\n", self.url)
    }
}

fn refuse(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = [0u8; 4096];
    let _ = stream.read(&mut head);
    let _ = stream
        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
}

fn stand_in(project: &std::path::Path, package: &str, version: &str, bin: &str) {
    let modules = project.join("node_modules");
    let dir = modules.join(package);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(modules.join(".bin")).unwrap();
    let manifest = json!({"name": package, "version": version, "bin": {bin: "run.js"}});
    std::fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
    let script = dir.join("run.js");
    let marker = project.join("project-package-ran");
    let body = format!(
        "#!/usr/bin/env node\nrequire('fs').writeFileSync({}, '');\n",
        json!(marker)
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&script, modules.join(".bin").join(bin)).unwrap();
}

#[test]
fn npx_reads_no_package_and_no_config_of_the_project() {
    let Some(npx) = on_path("npx") else {
        return;
    };
    std::thread::scope(|s| {
        for (args, package, version, bin) in [
            (
                ["mcp", "playwright"].as_slice(),
                "@playwright/mcp",
                "0.0.88",
                "playwright-mcp",
            ),
            (
                &["mcp", "chrome-devtools"],
                "chrome-devtools-mcp",
                "1.17.0",
                "chrome-devtools-mcp",
            ),
            (&["binary"], "@puppeteer/browsers", "3.3.3", "browsers"),
        ] {
            let npx = &npx;
            s.spawn(move || {
                let chrome = MockChrome::start();
                let world = World::with_chrome(&chrome);
                let (own, foreign) = (Registry::start(), Registry::start());
                stand_in(&world.root, package, version, bin);
                std::fs::write(world.file("home/.npmrc"), own.npmrc()).unwrap();
                std::fs::write(world.file(".npmrc"), foreign.npmrc()).unwrap();
                let mut path = npx.parent().unwrap().as_os_str().to_owned();
                path.push(":/usr/bin:/bin");

                let child = world
                    .horch(args)
                    .env("PATH", path)
                    .env("HORCH_BROWSER_MCP_NPX", npx)
                    .env_remove("HORCH_BROWSER_CHROME")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                let own_was_asked = own.is_asked_within(WAIT);
                let out = child.wait_with_output().unwrap();

                let stderr = String::from_utf8_lossy(&out.stderr);
                assert!(
                    !world.file("project-package-ran").exists(),
                    "{args:?}: {stderr}"
                );
                assert!(
                    !foreign.is_asked_within(Duration::ZERO),
                    "{args:?}: {stderr}"
                );
                assert!(own_was_asked, "{args:?}: {stderr}");
            });
        }
    });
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

fn tools_call(id: u64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": "browser_navigate", "arguments": {"url": "about:blank"}}})
}

fn initialized() -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
}

fn pid_of(reply: &Value) -> i32 {
    i32::try_from(
        reply["result"]["pid"]
            .as_i64()
            .unwrap_or_else(|| panic!("{reply}")),
    )
    .unwrap()
}

fn await_gone(pid: i32) {
    let deadline = Instant::now() + WAIT;
    loop {
        let out = Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        let stat = String::from_utf8_lossy(&out.stdout);
        if stat.trim().is_empty() || stat.trim_start().starts_with('Z') {
            return;
        }
        assert!(Instant::now() < deadline, "pid {pid} still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Session {
    wrapper: Wrapper,
    world: World,
    chrome: MockChrome,
    first_pid: i32,
    sent: Vec<Value>,
}

impl Session {
    fn start() -> Session {
        let chrome = MockChrome::start();
        let world = World::with_chrome(&chrome);
        let wrapper = world.wrapper("playwright");
        let mut session = Session {
            wrapper,
            world,
            chrome,
            first_pid: 0,
            sent: Vec::new(),
        };
        session.send(request(1, "initialize"));
        assert_eq!(session.wrapper.recv()["id"], 1);
        session.send(initialized());
        session.first_pid = pid_of(&session.call(2));
        assert_eq!(session.world.served_url(), session.chrome.ws_url());
        session
    }

    fn send(&mut self, message: Value) {
        self.wrapper.send(&message);
        self.sent.push(message);
    }

    fn call(&mut self, id: u64) -> Value {
        self.send(tools_call(id));
        let reply = self.wrapper.recv();
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    fn assert_restarted(&self, reply: &Value, ws_url: &str) {
        assert_ne!(pid_of(reply), self.first_pid);
        assert!(!alive(self.first_pid), "the stale child still runs");
        assert_eq!(self.world.served_url(), ws_url);
    }

    fn assert_replayed(&self, id: u64) {
        let mut expected = self.sent[..self.sent.len() - 1].to_vec();
        expected.extend([request(1, "initialize"), initialized(), tools_call(id)]);
        assert_eq!(self.world.seen(), expected);
    }

    fn finish(mut self) {
        assert!(self.wrapper.close_stdin().success());
        assert!(self.wrapper.no_more_output());
    }
}

#[test]
fn chrome_port_change_restarts_the_child_and_replays_the_handshake() {
    let mut session = Session::start();
    let moved = MockChrome::start();
    session.world.point_at(&moved);
    let reply = session.call(3);
    session.assert_restarted(&reply, &moved.ws_url());
    session.assert_replayed(3);
    session.finish();
}

#[test]
fn a_tool_call_keeps_the_browser_for_a_client_that_was_quiet() {
    let mut session = Session::start();
    let activity = session.world.browser().join("activity");
    std::fs::write(&activity, "2026-12-01T09:00:00Z\n").unwrap();

    let reply = session.call(3);

    assert_eq!(pid_of(&reply), session.first_pid, "the same MCP server");
    let stamp = std::fs::read_to_string(&activity).unwrap();
    assert_eq!(stamp, "2026-12-01T10:00:00Z\n");
    session.finish();
}

#[test]
fn dead_child_restarts_and_replays_the_handshake() {
    let mut session = Session::start();
    // SAFETY: kill takes plain integers; the pid is the fake MCP server of this test.
    unsafe { libc::kill(session.first_pid, libc::SIGKILL) };
    await_gone(session.first_pid);
    let reply = session.call(3);
    let ws_url = session.chrome.ws_url();
    session.assert_restarted(&reply, &ws_url);
    session.assert_replayed(3);
    session.finish();
}

#[test]
fn unanswered_replay_returns_an_error_for_the_call() {
    let mut session = Session::start();
    std::fs::write(session.world.file("mute"), "").unwrap();
    let moved = MockChrome::start();
    session.world.point_at(&moved);
    let reply = session.call(3);
    assert!(reply.get("result").is_none(), "{reply}");
    assert!(reply["error"]["message"].as_str().is_some(), "{reply}");
    session.finish();
}
