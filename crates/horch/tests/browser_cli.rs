#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;

const WS_PATH: &str = "/devtools/browser/cli-test";

struct MockChrome {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    closed: PathBuf,
    stubborn: bool,
    _tmp: tempfile::TempDir,
}

impl MockChrome {
    fn start() -> MockChrome {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let tmp = tempfile::tempdir().unwrap();
        let closed = tmp.path().join("closed");
        let marker = closed.clone();
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                answer(stream.unwrap(), port, &marker);
            }
        });
        MockChrome {
            port,
            stop,
            thread: Some(thread),
            closed,
            stubborn: false,
            _tmp: tmp,
        }
    }

    fn stubborn() -> MockChrome {
        let mut chrome = MockChrome::start();
        chrome.stubborn = true;
        chrome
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

fn answer(mut stream: TcpStream, port: u16, closed: &Path) {
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    if head.starts_with(format!("GET {WS_PATH} ").as_bytes()) {
        answer_command(&mut stream, closed);
        return;
    }
    let body = if head.starts_with(b"GET /json/version ") {
        format!(r#"{{"webSocketDebuggerUrl":"ws://127.0.0.1:{port}{WS_PATH}"}}"#)
    } else {
        r#"[{"type":"page","url":"about:blank","webSocketDebuggerUrl":"ws://p"}]"#.to_string()
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

fn answer_command(stream: &mut TcpStream, closed: &Path) {
    let accepted = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
        Connection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
    if stream.write_all(accepted.as_bytes()).is_err() {
        return;
    }
    let mut head = [0u8; 6];
    if stream.read_exact(&mut head).is_err() {
        return;
    }
    let mut command = vec![0u8; usize::from(head[1] & 0x7f)];
    if stream.read_exact(&mut command).is_err() {
        return;
    }
    for (i, byte) in command.iter_mut().enumerate() {
        *byte ^= head[2 + i % 4];
    }
    let command: Value = serde_json::from_slice(&command).unwrap();
    if command["method"] == "Browser.close" {
        std::fs::write(closed, b"").unwrap();
    }
    let reply = r#"{"id":1,"result":{"browserContextIds":[],"targetInfos":[]}}"#;
    let mut frame = vec![0x81, u8::try_from(reply.len()).unwrap()];
    frame.extend(reply.as_bytes());
    let _ = stream.write_all(&frame);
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
        self.root.join("state/browser/local")
    }

    fn fleet(&self, id: &str) -> PathBuf {
        self.root.join("state/browser/fleets").join(id)
    }

    fn in_fleet(&self, id: &str, args: &[&str]) -> String {
        let out = self
            .command(args)
            .env("HORCH_WORKSPACE_ID", id)
            .env(
                "HORCH_BROWSER_CHROME",
                self.root.join(format!("fake-chrome-{id}")),
            )
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn start_fleet(&self, id: &str, chrome: &MockChrome) -> (i32, i32) {
        let script = self.root.join(format!("fake-chrome-{id}"));
        self.write_fake_chrome(&script, &self.fleet(id).join("profile"), chrome);
        assert_eq!(
            self.in_fleet(id, &["endpoint"]),
            format!("{}\n", chrome.ws_url())
        );
        let dir = self.fleet(id);
        until(
            || pid_in(&dir, "supervisor.lock/owner", "pid").is_some(),
            "the fleet supervisor takes its lock",
        );
        let chrome_pid = pid_in(&dir, "state.json", "pid").unwrap();
        (
            chrome_pid,
            pid_in(&dir, "supervisor.lock/owner", "pid").unwrap(),
        )
    }

    fn instances(&self) -> Vec<PathBuf> {
        let fleets = std::fs::read_dir(self.root.join("state/browser/fleets"));
        let fleets = fleets.into_iter().flatten().flatten().map(|e| e.path());
        std::iter::once(self.browser()).chain(fleets).collect()
    }

    fn horch(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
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
            .env("HORCH_BROWSER_CHROME", self.root.join("fake-chrome"))
            .env("HORCH_NOW", "2026-12-01T10:00:00Z")
            .env("HORCH_BROWSER_POLL_MS", "50")
            .env("HORCH_NO_WATCHDOG", "1");
        command
    }

    fn binary_without_override(&self, npx_body: &str) -> Output {
        let npx = self.root.join("fake-npx");
        std::fs::write(&npx, format!("#!/bin/sh\n{npx_body}\n")).unwrap();
        std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
        self.command(&["binary"])
            .env_remove("HORCH_BROWSER_CHROME")
            .env("HORCH_BROWSER_MCP_NPX", npx)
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
        let script = self.root.join("fake-chrome");
        self.write_fake_chrome(&script, &self.browser().join("profile"), chrome);
    }

    fn write_fake_chrome(&self, script: &Path, profile: &Path, chrome: &MockChrome) {
        let body = format!(
            "echo run >> '{runs}'\necho starting >&2\nmkdir -p '{profile}'\n\
             printf '%s\\n%s' '{port}' '{WS_PATH}' > '{profile}/DevToolsActivePort.part'\n\
             mv '{profile}/DevToolsActivePort.part' '{profile}/DevToolsActivePort'\n\
             {trap}\nfor i in $(seq 1200); do\n[ -e '{closed}' ] && exit 0\nsleep 0.05\ndone",
            runs = self.root.join("runs").display(),
            profile = profile.display(),
            port = chrome.port,
            trap = if chrome.stubborn { "trap '' TERM" } else { ":" },
            closed = chrome.closed.display(),
        );
        std::fs::write(script, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn runs(&self) -> usize {
        std::fs::read_to_string(self.root.join("runs"))
            .unwrap()
            .lines()
            .count()
    }

    fn read_json(&self, file: &str) -> Option<Value> {
        read_json_in(&self.browser(), file)
    }

    fn recorded_pid(&self) -> Option<i32> {
        i32::try_from(self.read_json("state.json")?["pid"].as_i64()?).ok()
    }

    fn supervisor_pid(&self) -> Option<i32> {
        i32::try_from(self.read_json("supervisor.lock/owner")?["pid"].as_i64()?).ok()
    }

    fn starting_supervisor_pid(&self) -> Option<i32> {
        i32::try_from(self.read_json("state.json")?["supervisor"]["pid"].as_i64()?).ok()
    }

    fn started(&self, chrome: &MockChrome) -> (i32, i32) {
        self.fake_chrome_for(chrome);
        self.stdout(&["endpoint"]);
        until(
            || self.supervisor_pid().is_some(),
            "the supervisor takes its lock",
        );
        (self.recorded_pid().unwrap(), self.supervisor_pid().unwrap())
    }

    fn assert_stopped(&self, chrome_pid: i32, supervisor_pid: i32) {
        until(|| !alive(chrome_pid), "Chrome ends");
        until(|| !alive(supervisor_pid), "the supervisor ends");
        assert!(!self.browser().join("profile/DevToolsActivePort").exists());
        assert!(!self.browser().join("state.json").exists());
        assert!(!self.browser().join("start.lock").exists());
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for dir in self.instances() {
            let found = [
                pid_in(&dir, "supervisor.lock/owner", "pid"),
                read_json_in(&dir, "state.json")
                    .and_then(|s| i32::try_from(s["supervisor"]["pid"].as_i64()?).ok()),
                pid_in(&dir, "state.json", "pid"),
            ];
            for pid in found.into_iter().flatten() {
                // SAFETY: killpg takes plain integers; the group is a detached process of this test.
                unsafe { libc::killpg(pid, libc::SIGKILL) };
            }
        }
    }
}

fn read_json_in(dir: &Path, file: &str) -> Option<Value> {
    let raw = std::fs::read(dir.join(file)).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn pid_in(dir: &Path, file: &str, key: &str) -> Option<i32> {
    i32::try_from(read_json_in(dir, file)?[key].as_i64()?).ok()
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn until(done: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !done() {
        assert!(Instant::now() < deadline, "too late: {what}");
        std::thread::sleep(Duration::from_millis(20));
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
fn binary_prints_only_the_override_path() {
    let w = World::new();
    w.fake_chrome(":");

    let text = w.stdout(&["binary"]);

    assert_eq!(text, format!("{}\n", w.root.join("fake-chrome").display()));
}

#[test]
fn binary_prints_only_the_path_of_the_installed_shell() {
    let w = World::new();
    let shell = w
        .root
        .join("data/horch/browser-bin/chrome-headless-shell-159.0.8154.112/chrome-headless-shell");
    std::fs::create_dir_all(shell.parent().unwrap()).unwrap();
    std::fs::write(&shell, "").unwrap();

    let out = w.binary_without_override("exit 1");

    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{}\n", shell.display())
    );
}

#[test]
fn binary_refuses_a_download_that_is_not_the_pinned_one() {
    let w = World::new();
    let out = w.binary_without_override(
        "bin=\"$7/chrome-headless-shell/linux-1/chrome-headless-shell-linux64/chrome-headless-shell\"\n\
         mkdir -p \"$(dirname \"$bin\")\"\ntouch \"$bin\"\n\
         echo \"chrome-headless-shell@159.0.8154.112 $bin\"",
    );

    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 2, "{stderr}");
    assert!(stderr.contains("not the pinned files"), "{stderr}");
}

#[test]
fn binary_fails_with_one_line_when_the_install_fails() {
    let w = World::new();
    let out = w.binary_without_override("echo broken >&2\nexit 1");

    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    let last = stderr.lines().last().unwrap_or_default();
    assert!(last.starts_with("horch: "), "{stderr}");
    assert!(last.contains("HORCH_BROWSER_CHROME"), "{stderr}");
    assert!(last.contains("`horch browser binary`"), "{stderr}");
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

#[test]
fn endpoint_starts_one_detached_supervisor_and_records_it() {
    let w = World::new();
    let chrome = MockChrome::start();

    let (_, supervisor) = w.started(&chrome);
    w.stdout(&["endpoint"]);

    assert_eq!(w.supervisor_pid(), Some(supervisor), "it is not replaced");
    assert_eq!(w.starting_supervisor_pid(), Some(supervisor));
    // SAFETY: getsid takes a plain integer and touches no memory.
    let session = unsafe { libc::getsid(supervisor) };
    assert_eq!(session, supervisor, "its own session");
}

#[test]
fn endpoint_replaces_a_killed_supervisor() {
    let w = World::new();
    let chrome = MockChrome::start();
    let (pid, first) = w.started(&chrome);
    // SAFETY: kill takes plain integers; the pid is the supervisor of this test.
    unsafe { libc::kill(first, libc::SIGKILL) };
    until(|| !alive(first), "the first supervisor ends");

    w.stdout(&["endpoint"]);

    let second = w.starting_supervisor_pid().unwrap();
    assert_ne!(second, first);
    until(
        || w.supervisor_pid() == Some(second),
        "the second supervisor takes the lock",
    );
    assert_eq!((w.recorded_pid(), w.runs()), (Some(pid), 1));
}

#[test]
fn a_supervisor_ends_on_sigterm_and_leaves_chrome() {
    let w = World::new();
    let chrome = MockChrome::start();
    let (pid, supervisor) = w.started(&chrome);
    // SAFETY: kill takes plain integers; the pid is the supervisor of this test.
    unsafe { libc::kill(supervisor, libc::SIGTERM) };
    until(|| !alive(supervisor), "the supervisor ends");
    assert!(
        !w.browser().join("supervisor.lock").exists(),
        "it gave up its lock"
    );
    assert!(alive(pid));
    assert_eq!(w.recorded_pid(), Some(pid));
}

#[test]
fn the_supervisor_stops_an_idle_chrome_and_ends() {
    let w = World::new();
    let chrome = MockChrome::start();
    w.fake_chrome_for(&chrome);
    w.stdout(&["endpoint", "--idle-timeout", "0"]);
    until(
        || w.supervisor_pid().is_some(),
        "the supervisor takes its lock",
    );
    let (pid, supervisor) = (w.recorded_pid().unwrap(), w.supervisor_pid().unwrap());
    assert!(alive(pid), "the recent endpoint call keeps it");

    std::fs::write(w.browser().join("activity"), "2026-12-01T09:00:00Z\n").unwrap();

    w.assert_stopped(pid, supervisor);
    assert!(chrome.closed.exists(), "it got Browser.close");
}

#[test]
fn stop_closes_chrome_and_is_idempotent() {
    let w = World::new();
    let chrome = MockChrome::start();
    let (pid, supervisor) = w.started(&chrome);

    assert_eq!(w.stdout(&["stop"]), "The shared Chrome is stopped.\n");

    w.assert_stopped(pid, supervisor);
    assert!(chrome.closed.exists(), "it got Browser.close");
    assert_eq!(w.stdout(&["stop"]), "The shared Chrome was not running.\n");
    assert_eq!(
        w.stdout(&["stop", "--force"]),
        "The shared Chrome was not running.\n"
    );
}

#[test]
fn a_forced_stop_kills_the_group_of_a_stubborn_chrome() {
    let w = World::new();
    let chrome = MockChrome::stubborn();
    let (pid, supervisor) = w.started(&chrome);

    w.stdout(&["stop", "--force"]);

    w.assert_stopped(pid, supervisor);
    assert!(!chrome.closed.exists(), "a forced stop sends no command");
}

#[test]
fn stop_does_not_signal_a_recycled_pid() {
    let w = World::new();
    let mut bystander = Command::new("sleep").arg("60").spawn().unwrap();
    let state = serde_json::json!({
        "pid": bystander.id(), "started": 1, "port": 9, "ws_url": "ws://127.0.0.1:9/x",
        "profile": w.browser().join("profile"), "launched_at": "2026-12-01T09:00:00Z",
        "idle_timeout_secs": 600, "supervisor": {"pid": bystander.id(), "started": 1},
    });
    std::fs::create_dir_all(w.browser()).unwrap();
    std::fs::write(w.browser().join("state.json"), state.to_string()).unwrap();

    let stopped = [w.horch(&["stop"]), w.horch(&["stop", "--force"])];

    let untouched = bystander.try_wait().unwrap().is_none();
    bystander.kill().unwrap();
    bystander.wait().unwrap();
    assert!(untouched);
    assert!(stopped.iter().all(|out| out.status.success()));
    assert!(!w.browser().join("state.json").exists());
}

#[test]
fn status_shows_the_supervisor_the_contexts_and_the_idle_time() {
    let w = World::new();
    let chrome = MockChrome::start();
    let (_, supervisor) = w.started(&chrome);
    std::fs::write(w.browser().join("activity"), "2026-12-01T09:00:00Z\n").unwrap();
    until(
        || w.browser().join("supervisor.lock/idle_since").exists(),
        "the countdown starts",
    );

    let json = w.json(&["status", "--json"]);
    let text = w.stdout(&["status"]);

    assert_eq!(json["supervisor"]["pid"], supervisor);
    assert_eq!(json["supervisor"]["alive"], true);
    assert_eq!(json["contexts"], 0);
    assert_eq!(json["idle_secs"], 0);
    assert_eq!(json["idle_timeout_secs"], 600);
    for line in [
        format!("supervisor:    {supervisor} (alive)"),
        "contexts:      0".to_string(),
        "idle:          0s of 600s".to_string(),
    ] {
        assert!(text.contains(&line), "{text}");
    }
}

#[test]
fn help_hides_supervise() {
    let w = World::new();
    let help = w.stdout(&["--help"]);
    assert!(help.contains("stop"), "{help}");
    assert!(!help.contains("supervise"), "{help}");
}

#[test]
fn two_fleets_run_two_chromes_and_stop_of_one_leaves_the_other() {
    let w = World::new();
    let (chrome_a, chrome_b) = (MockChrome::start(), MockChrome::start());
    let (pid_a, supervisor_a) = w.start_fleet("wa", &chrome_a);
    let (pid_b, supervisor_b) = w.start_fleet("wb", &chrome_b);

    let supervisor_a_now = pid_in(&w.fleet("wa"), "supervisor.lock/owner", "pid");
    assert_eq!(supervisor_a_now, Some(supervisor_a), "wa keeps its own");

    let stopped = w.in_fleet("wa", &["stop"]);

    assert_eq!(stopped, "The shared Chrome is stopped.\n");
    until(|| !alive(pid_a) && !alive(supervisor_a), "fleet wa ends");
    assert!(chrome_a.closed.exists());
    assert!(alive(pid_b) && alive(supervisor_b), "fleet wb runs on");
    assert!(!chrome_b.closed.exists());
    let status_b: Value = serde_json::from_str(&w.in_fleet("wb", &["status", "--json"])).unwrap();
    assert_eq!(status_b["running"], true);
    assert_eq!(status_b["fleet"], "wb");
    assert_eq!(status_b["ws_url"], chrome_b.ws_url());
}

fn fleet_whose_supervisor_was_killed(w: &World, chrome: &MockChrome) -> i32 {
    let (pid, supervisor) = w.start_fleet("wa", chrome);
    // SAFETY: kill takes plain integers; the pid is the supervisor of this test.
    unsafe { libc::kill(supervisor, libc::SIGKILL) };
    until(|| !alive(supervisor), "the supervisor of wa ends");
    let state_file = w.fleet("wa").join("state.json");
    let mut state = read_json_in(&w.fleet("wa"), "state.json").unwrap();
    state["idle_timeout_secs"] = 0.into();
    std::fs::write(state_file, state.to_string()).unwrap();
    std::fs::write(w.fleet("wa").join("activity"), "2026-12-01T09:00:00Z\n").unwrap();
    pid
}

#[test]
fn a_chrome_whose_supervisor_was_killed_ends_after_another_fleet_starts_one() {
    let w = World::new();
    let (chrome_a, chrome_b) = (MockChrome::start(), MockChrome::start());
    let pid_a = fleet_whose_supervisor_was_killed(&w, &chrome_a);
    assert!(alive(pid_a), "no supervisor stops it");

    let (pid_b, _) = w.start_fleet("wb", &chrome_b);

    until(|| !alive(pid_a), "the old Chrome ends");
    assert!(chrome_a.closed.exists(), "it got Browser.close");
    assert!(alive(pid_b), "the new Chrome runs on");
}

#[test]
fn status_names_an_old_chrome_of_another_fleet() {
    let w = World::new();
    let chrome = MockChrome::start();
    let pid = fleet_whose_supervisor_was_killed(&w, &chrome);

    let json = w.json(&["status", "--json"]);
    let text = w.stdout(&["status"]);

    assert_eq!(
        json["left_behind"],
        serde_json::json!([{"fleet": "wa", "pid": pid}])
    );
    let line = format!("old Chrome:    pid {pid} of fleet wa has no current supervisor");
    assert!(text.contains(&line), "{text}");
    let own: Value = serde_json::from_str(&w.in_fleet("wa", &["status", "--json"])).unwrap();
    assert_eq!(own["left_behind"], serde_json::json!([]));
}

#[test]
fn status_all_and_stop_all_cover_every_instance() {
    let w = World::new();
    let chromes = [
        MockChrome::start(),
        MockChrome::start(),
        MockChrome::start(),
    ];
    let (local, local_supervisor) = w.started(&chromes[0]);
    let (pid_a, _) = w.start_fleet("wa", &chromes[1]);
    let (pid_b, _) = w.start_fleet("wb", &chromes[2]);

    let all = w.json(&["status", "--all", "--json"]);
    let text = w.stdout(&["status", "--all"]);

    let fleets: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["fleet"])
        .collect();
    assert_eq!(
        fleets,
        [&Value::Null, &Value::from("wa"), &Value::from("wb")]
    );
    assert!(
        all.as_array().unwrap().iter().all(|s| s["running"] == true),
        "{all}"
    );
    assert_eq!(text.matches("shared Chrome: running").count(), 3, "{text}");

    let stopped = w.stdout(&["stop", "--all"]);

    assert_eq!(
        stopped,
        "local: The shared Chrome is stopped.\n\
         fleet wa: The shared Chrome is stopped.\n\
         fleet wb: The shared Chrome is stopped.\n"
    );
    w.assert_stopped(local, local_supervisor);
    until(|| !alive(pid_a) && !alive(pid_b), "both fleet Chromes end");
    let after = w.json(&["status", "--all", "--json"]);
    assert!(
        after
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["running"] == false),
        "{after}"
    );
}

#[test]
fn status_all_with_no_instance_prints_none() {
    let w = World::new();
    assert_eq!(
        w.json(&["status", "--all", "--json"]),
        serde_json::json!([])
    );
    assert_eq!(
        w.stdout(&["stop", "--all"]),
        "No shared Chrome was running.\n"
    );
}
