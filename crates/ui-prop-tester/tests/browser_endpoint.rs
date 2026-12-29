#![cfg(unix)]

mod websocket_support;

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::Parser;
use serde_json::{json, Value};
use tempfile::TempDir;
use ui_prop_tester::browser::endpoint::{Endpoint, EndpointProvider, SystemEndpoints};
use ui_prop_tester::browser::shared_local::SharedLocal;
use ui_prop_tester::browser::{find_chrome, headless_shell, open_with};
use ui_prop_tester::cli::{BrowserCommand, Cli, Command as CliCommand};
use ui_prop_tester::trace::{write_trace_file, Trace, TraceHeader, TraceState, Violation};
use ui_prop_tester::{BrowserConfig, DriverError, DriverKind};
use websocket_support::{accept, Message};

const ORIGIN: &str = "http://127.0.0.1:4321/";
const HELPER_CHROME: &str = "BROWSER_ENDPOINT_HELPER_CHROME";

struct MockBrowser {
    url: String,
    directory: TempDir,
    methods: Arc<Mutex<Vec<String>>>,
}

impl MockBrowser {
    fn start() -> MockBrowser {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the mock browser");
        let url = format!(
            "ws://{}/devtools/browser/mock",
            listener.local_addr().expect("mock browser address")
        );
        let directory = tempfile::tempdir().expect("mock browser directory");
        let methods = Arc::new(Mutex::new(Vec::new()));
        let browser = MockBrowser {
            url: url.clone(),
            directory,
            methods: methods.clone(),
        };
        let closed = browser.path("closed");
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (url, methods, closed) = (url.clone(), methods.clone(), closed.clone());
                std::thread::spawn(move || answer(stream, &url, &methods, &closed));
            }
        });
        browser
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn count(&self, method: &str) -> usize {
        let methods = self.methods.lock().unwrap();
        methods.iter().filter(|seen| *seen == method).count()
    }

    fn chrome(&self) -> PathBuf {
        let body = format!(
            "echo \"$$ $*\" >> '{launches}'\n\
             echo 'DevTools listening on {url}' >&2\n\
             while [ ! -e '{closed}' ]; do sleep 0.05; done\n",
            launches = self.path("launches").display(),
            url = self.url,
            closed = self.path("closed").display(),
        );
        script(&self.path("chrome"), &body)
    }

    fn launches(&self) -> Vec<(i32, String)> {
        fs::read_to_string(self.path("launches"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(pid, args)| (pid.parse().expect("a process id"), args.to_string()))
            .collect()
    }

    fn only_launch(&self) -> (i32, String) {
        let launches = self.launches();
        assert_eq!(launches.len(), 1, "{launches:?}");
        launches.into_iter().next().unwrap()
    }

    fn assert_dedicated(&self) {
        assert!(self.count("Browser.close") >= 1, "no dedicated browser");
        assert_eq!(self.count("Target.createBrowserContext"), 0);
    }

    fn assert_shared(&self) {
        assert!(self.count("Target.createBrowserContext") >= 1);
        assert_eq!(self.count("Browser.close"), 0);
    }
}

fn answer(stream: TcpStream, url: &str, methods: &Mutex<Vec<String>>, closed: &Path) {
    let mut start = [0u8; 18];
    while stream
        .peek(&mut start)
        .is_ok_and(|read| read > 0 && read < start.len())
    {
        std::thread::sleep(Duration::from_millis(1));
    }
    if &start == b"GET /json/version " {
        return answer_version(stream, url);
    }
    let Ok(mut socket) = accept(stream) else {
        return;
    };
    while let Ok(message) = socket.read() {
        let Message::Text(text) = message else {
            continue;
        };
        let request: Value = serde_json::from_str(&text).expect("a CDP message");
        let method = request["method"].as_str().expect("a method");
        methods.lock().unwrap().push(method.to_string());
        if method == "Browser.close" {
            fs::write(closed, "").expect("mark the browser closed");
        }
        let response = json!({"id": request["id"], "result": reply(method)});
        if socket.send(&response.to_string()).is_err() {
            return;
        }
    }
}

fn answer_version(mut stream: TcpStream, url: &str) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(read) if read > 0 => request.extend_from_slice(&chunk[..read]),
            _ => return,
        }
    }
    let body = json!({"webSocketDebuggerUrl": url}).to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

fn reply(method: &str) -> Value {
    match method {
        "Target.getTargets" => json!({"targetInfos": [
            {"targetId": "existing-page", "type": "page", "url": ORIGIN},
        ]}),
        "Target.createBrowserContext" => json!({"browserContextId": "context-1"}),
        "Target.createTarget" => json!({"targetId": "new-page"}),
        "Target.attachToTarget" => json!({"sessionId": "session-1"}),
        "Page.getFrameTree" => json!({"frameTree": {"frame": {"id": "frame-1"}}}),
        _ => json!({}),
    }
}

fn script(path: &Path, body: &str) -> PathBuf {
    let source = path.with_extension("source");
    let text = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}");
    fs::write(&source, text).expect("write the script source");
    let copied = Command::new("/bin/sh")
        .args(["-c", "cp \"$1\" \"$2\" && chmod 755 \"$2\"", "sh"])
        .args([&source, path])
        .status()
        .expect("install the script");
    assert!(copied.success());
    let warmed = Command::new(path).arg("warm").status();
    assert!(warmed.expect("warm the script").success());
    path.to_path_buf()
}

struct Horch {
    directory: TempDir,
}

impl Horch {
    fn new(body: &str) -> Horch {
        let directory = tempfile::tempdir().expect("horch directory");
        let calls = directory.path().join("calls");
        script(
            &directory.path().join("horch"),
            &format!("echo \"$*\" >> '{}'\n{body}\n", calls.display()),
        );
        Horch { directory }
    }

    fn path(&self) -> PathBuf {
        self.directory.path().join("horch")
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.directory.path().join("calls")).unwrap_or_default()
    }

    fn search_path(&self) -> String {
        let node = self.directory.path().join("node");
        if !node.exists() {
            std::os::unix::fs::symlink(node_program(), node).expect("node link");
        }
        format!("{}:/usr/bin:/bin", self.directory.path().display())
    }
}

fn node_program() -> PathBuf {
    let output = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .expect("node");
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

fn endpoints<'a>(horch: &Path, local: &'a SharedLocal) -> SystemEndpoints<'a> {
    SystemEndpoints {
        endpoint: None,
        horch: Some(horch.to_path_buf()),
        local,
    }
}

fn settings() -> BrowserConfig {
    serde_json::from_value(recorded_settings()).expect("settings recorded before own_chrome")
}

fn settings_with(chrome: PathBuf) -> BrowserConfig {
    BrowserConfig {
        chrome: Some(chrome),
        ..settings()
    }
}

fn recorded_settings() -> Value {
    json!({
        "origin": ORIGIN,
        "headless": false,
        "no_sandbox": false,
        "width": 800,
        "height": 600,
        "device_scale_factor": 1.0,
        "grant_permissions": [],
        "virtual_time_policy": null,
        "headers": [],
        "cookies": [],
        "allow_urls": [],
        "instrument_javascript": false,
        "coverage_symbols": null,
        "remote_debugger": null,
        "create_target": false,
        "chrome": null,
    })
}

fn setup_message<T: std::fmt::Debug>(result: Result<T, DriverError>) -> String {
    match result {
        Err(DriverError::Setup(message)) => message,
        other => panic!("expected a setup error, got {other:?}"),
    }
}

fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn wait_for_death(pid: i32) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while alive(pid) {
        assert!(Instant::now() < deadline, "process {pid} still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn tool(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ui-prop-tester"));
    command.args(args);
    for name in [
        "HORCH_BROWSER_ENDPOINT",
        "UI_PROP_TESTER_CHROME",
        "UI_PROP_TESTER_NO_HORCH",
        "UI_PROP_TESTER_OWN_CHROME",
    ] {
        command.env_remove(name);
    }
    command
}

fn run(command: &mut Command) -> (i32, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().expect("run ui-prop-tester");
    let text = [stdout, stderr].concat();
    (
        status.code().expect("an exit code"),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn failing_trace(directory: &Path, target: Value) -> PathBuf {
    let state = |index, action, violations| TraceState {
        index,
        timestamp_ms: index,
        action,
        state: json!({}),
        cells: json!({}),
        violations,
        screenshot: None,
    };
    let violation = Violation {
        property: "intact".into(),
        state_index: 1,
        path: String::new(),
        message: None,
        cells: json!({}),
    };
    let trace = Trace {
        header: TraceHeader {
            tool_version: "0.0.0".into(),
            driver: DriverKind::Browser,
            seed: 1,
            target,
            specification: None,
            started_unix_ms: 0,
            coverage_symbols: None,
        },
        states: vec![
            state(0, None, Vec::new()),
            state(1, Some(json!({"kind": "wait", "ms": 1})), vec![violation]),
        ],
        summary: None,
    };
    let path = directory.join("failing.trace");
    write_trace_file(&path, &trace).expect("write the trace");
    path
}

fn browser_run(kind: &str, browser: &MockBrowser, own_chrome_recorded: bool) -> Command {
    let chrome = browser.chrome();
    let chrome = chrome.to_str().unwrap();
    let output = browser.path("out.trace");
    let output = output.to_str().unwrap();
    match kind {
        "shrink" => {
            let mut target = recorded_settings();
            target["chrome"] = json!(chrome);
            target["own_chrome"] = json!(own_chrome_recorded);
            let trace = failing_trace(browser.directory.path(), target);
            tool(&[
                "browser",
                "shrink",
                "--trace",
                trace.to_str().unwrap(),
                "--output-path",
                output,
            ])
        }
        "fuzz" => tool(&[
            "browser",
            "fuzz",
            "--chrome",
            chrome,
            "--runs-max",
            "1",
            "--actions-max",
            "1",
            "--output-path",
            output,
            ORIGIN,
        ]),
        _ => tool(&[
            "browser",
            "test",
            "--chrome",
            chrome,
            "--actions-max",
            "1",
            "--output-path",
            output,
            ORIGIN,
        ]),
    }
}

#[test]
fn an_external_debugger_bypasses_every_other_setting() {
    let horch = Horch::new("exit 3");
    let local = SharedLocal::new();
    let mut settings = settings();
    settings.remote_debugger = Some("http://127.0.0.1:1".into());
    settings.own_chrome = true;
    settings.chrome = Some("/missing/chrome".into());
    let mut endpoints = endpoints(&horch.path(), &local);
    endpoints.endpoint = Some("ws://127.0.0.1:1/devtools/browser/x".into());
    let found = endpoints.resolve(&settings).expect("resolve");
    assert_eq!(found, Endpoint::External("http://127.0.0.1:1".into()));
    assert_eq!(horch.calls(), "");
}

#[test]
fn opening_an_external_debugger_never_calls_horch() {
    let browser = MockBrowser::start();
    let horch = Horch::new("exit 3");
    let local = SharedLocal::new();
    let mut settings = settings();
    settings.remote_debugger = Some(browser.url.clone());
    drop(open_with(&settings, &endpoints(&horch.path(), &local)).expect("open"));
    assert_eq!(horch.calls(), "");
    assert_eq!(browser.count("Target.createBrowserContext"), 0);
    assert_eq!(browser.count("Target.detachFromTarget"), 1);
}

#[test]
fn own_chrome_comes_before_the_chrome_binary_and_the_shared_endpoint() {
    let horch = Horch::new("exit 3");
    let local = SharedLocal::new();
    let mut settings = settings();
    settings.own_chrome = true;
    settings.chrome = Some("/missing/chrome".into());
    let mut endpoints = endpoints(&horch.path(), &local);
    endpoints.endpoint = Some("ws://127.0.0.1:1/devtools/browser/x".into());
    let found = endpoints.resolve(&settings).expect("resolve");
    assert_eq!(found, Endpoint::OwnChrome);
    assert_eq!(horch.calls(), "");
}

#[test]
fn opening_with_own_chrome_launches_and_closes_a_dedicated_browser() {
    let browser = MockBrowser::start();
    let local = SharedLocal::new();
    let mut settings = settings();
    settings.own_chrome = true;
    settings.chrome = Some(browser.chrome());
    drop(open_with(&settings, &endpoints(Path::new("/missing/horch"), &local)).expect("open"));
    let (pid, args) = browser.only_launch();
    assert!(!args.contains("--headless"), "{args}");
    assert!(!alive(pid));
    browser.assert_dedicated();
}

#[test]
fn an_explicit_chrome_binary_runs_process_local_and_comes_before_the_shared_endpoint() {
    let browser = MockBrowser::start();
    let horch = Horch::new("exit 3");
    let local = SharedLocal::new();
    let mut settings = settings();
    settings.chrome = Some(browser.chrome());
    let mut endpoints = endpoints(&horch.path(), &local);
    endpoints.endpoint = Some("ws://127.0.0.1:1/devtools/browser/x".into());
    let found = endpoints.resolve(&settings).expect("resolve");
    assert_eq!(found, Endpoint::ProcessLocal(browser.url.clone()));
    assert_eq!(horch.calls(), "");
    let (_, args) = browser.only_launch();
    assert!(args.contains("--headless"), "{args}");
    local.shutdown();
}

#[test]
fn the_endpoint_variable_is_verified_and_used_in_shared_mode() {
    let browser = MockBrowser::start();
    let horch = Horch::new("exit 3");
    let local = SharedLocal::new();
    let mut endpoints = endpoints(&horch.path(), &local);
    endpoints.endpoint = Some(browser.url.clone());
    let found = endpoints.resolve(&settings()).expect("resolve");
    assert_eq!(found, Endpoint::Shared(browser.url.clone()));
    drop(open_with(&settings(), &endpoints).expect("open"));
    assert_eq!(horch.calls(), "");
    browser.assert_shared();
}

#[test]
fn an_endpoint_variable_that_names_another_browser_is_refused() {
    let browser = MockBrowser::start();
    let local = SharedLocal::new();
    let mut endpoints = endpoints(Path::new("/missing/horch"), &local);
    endpoints.endpoint = Some(browser.url.replace("/mock", "/stale"));
    let message = setup_message(endpoints.resolve(&settings()));
    assert!(message.starts_with("HORCH_BROWSER_ENDPOINT: "), "{message}");
    assert!(message.contains(&browser.url), "{message}");
}

#[test]
fn an_endpoint_variable_that_does_not_answer_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a port");
    let address = listener.local_addr().expect("the port");
    drop(listener);
    let local = SharedLocal::new();
    let mut endpoints = endpoints(Path::new("/missing/horch"), &local);
    endpoints.endpoint = Some(format!("ws://{address}/devtools/browser/x"));
    let message = setup_message(endpoints.resolve(&settings()));
    assert!(message.starts_with("HORCH_BROWSER_ENDPOINT: "), "{message}");
}

#[test]
fn an_endpoint_variable_that_is_not_a_websocket_url_is_refused() {
    let local = SharedLocal::new();
    let mut endpoints = endpoints(Path::new("/missing/horch"), &local);
    endpoints.endpoint = Some("http://127.0.0.1:1".into());
    let message = setup_message(endpoints.resolve(&settings()));
    assert!(message.contains("is not a ws:// URL"), "{message}");
}

#[test]
fn horch_gives_the_shared_endpoint() {
    let browser = MockBrowser::start();
    let horch = Horch::new(&format!("echo '{}'", browser.url));
    let local = SharedLocal::new();
    let endpoints = endpoints(&horch.path(), &local);
    let found = endpoints.resolve(&settings()).expect("resolve");
    assert_eq!(found, Endpoint::Shared(browser.url.clone()));
    assert_eq!(horch.calls(), "browser endpoint\n");
    drop(open_with(&settings(), &endpoints).expect("open"));
    browser.assert_shared();
}

#[test]
fn a_failure_of_horch_is_surfaced() {
    let horch = Horch::new("echo 'no Chrome on this machine' >&2\nexit 7");
    let local = SharedLocal::new();
    let message = setup_message(endpoints(&horch.path(), &local).resolve(&settings()));
    assert!(message.contains("horch browser endpoint"), "{message}");
    assert!(message.contains("no Chrome on this machine"), "{message}");
    assert!(message.contains('7'), "{message}");
}

#[test]
fn an_answer_of_horch_that_is_not_a_websocket_url_is_refused() {
    let horch = Horch::new("echo nothing");
    let local = SharedLocal::new();
    let message = setup_message(endpoints(&horch.path(), &local).resolve(&settings()));
    assert!(message.contains("is not a ws:// URL"), "{message}");
}

#[test]
fn a_horch_that_cannot_run_is_surfaced() {
    let directory = tempfile::tempdir().expect("a directory");
    let blocked = directory.path().join("horch");
    fs::write(&blocked, "").expect("write a file that cannot run");
    let local = SharedLocal::new();
    let message = setup_message(endpoints(&blocked, &local).resolve(&settings()));
    assert!(message.contains("cannot run"), "{message}");
}

#[test]
fn a_missing_or_disabled_horch_falls_back_to_the_process_local_browser() {
    for horch in [Some(PathBuf::from("/missing/horch")), None] {
        let browser = MockBrowser::start();
        let local = SharedLocal::new();
        let running = settings_with(browser.chrome());
        local.websocket_url(&running).expect("launch");
        let endpoints = SystemEndpoints {
            endpoint: None,
            horch,
            local: &local,
        };
        let message = setup_message(endpoints.resolve(&settings()));
        assert!(
            message.contains("this process already shares") || message.contains("no Chromium"),
            "{message}"
        );
        local.shutdown();
    }
}

#[test]
fn the_process_local_browser_serves_every_driver_until_the_guard_drops() {
    let browser = MockBrowser::start();
    let (local, settings) = (SharedLocal::new(), settings_with(browser.chrome()));
    let endpoints = endpoints(Path::new("/missing/horch"), &local);
    let guard = local.guard();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| drop(open_with(&settings, &endpoints).expect("open")));
        }
    });
    let (pid, args) = browser.only_launch();
    assert!(args.contains("--headless"), "{args}");
    assert!(alive(pid));
    assert_eq!(browser.count("Target.createBrowserContext"), 4);
    assert_eq!(browser.count("Target.disposeBrowserContext"), 4);
    browser.assert_shared();
    drop(guard);
    assert!(!alive(pid));
}

#[test]
fn the_process_local_browser_stops_with_the_last_guard() {
    let browser = MockBrowser::start();
    let (local, settings) = (SharedLocal::new(), settings_with(browser.chrome()));
    let (first, second) = (local.guard(), local.guard());
    local.websocket_url(&settings).expect("launch");
    let (pid, _) = browser.only_launch();
    drop(first);
    assert!(alive(pid));
    drop(second);
    assert!(!alive(pid));
}

#[test]
fn a_dead_process_local_browser_is_launched_again() {
    let browser = MockBrowser::start();
    let (local, settings) = (SharedLocal::new(), settings_with(browser.chrome()));
    local.websocket_url(&settings).expect("launch");
    let (pid, _) = browser.only_launch();
    unsafe { libc::kill(pid, libc::SIGKILL) };
    let deadline = Instant::now() + Duration::from_secs(120);
    while browser.launches().len() < 2 {
        assert!(Instant::now() < deadline, "no second launch");
        let url = local.websocket_url(&settings).expect("launch again");
        assert_eq!(url, browser.url);
    }
    let (replacement, _) = browser.launches()[1].clone();
    assert!(!alive(pid));
    assert!(alive(replacement));
    local.shutdown();
    assert!(!alive(replacement));
}

#[test]
fn a_second_binary_is_refused_while_the_process_local_browser_runs() {
    let (first, second) = (MockBrowser::start(), MockBrowser::start());
    let local = SharedLocal::new();
    let running = settings_with(first.chrome());
    local.websocket_url(&running).expect("launch");
    let other = settings_with(second.chrome());
    let message = setup_message(local.websocket_url(&other));
    assert!(message.contains("--own-chrome"), "{message}");
    assert!(second.launches().is_empty());
    local.shutdown();
    let url = local.websocket_url(&other).expect("launch the second");
    assert_eq!(url, second.url);
    local.shutdown();
}

#[test]
fn a_process_local_browser_that_cannot_start_is_surfaced() {
    let settings = settings_with("/missing/chrome".into());
    let message = setup_message(SharedLocal::new().websocket_url(&settings));
    assert!(message.contains("/missing/chrome"), "{message}");
}

#[test]
fn the_helper_process_leaves_the_process_local_browser_to_the_exit_handler() {
    let Some(chrome) = std::env::var_os(HELPER_CHROME) else {
        return;
    };
    let mut settings = settings();
    settings.chrome = Some(chrome.into());
    drop(ui_prop_tester::browser::open(&settings).expect("open"));
}

#[test]
fn the_process_local_browser_stops_when_the_process_exits() {
    let browser = MockBrowser::start();
    let status = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "--exact",
            "the_helper_process_leaves_the_process_local_browser_to_the_exit_handler",
        ])
        .env(HELPER_CHROME, browser.chrome())
        .status()
        .expect("run the helper process");
    assert!(status.success());
    let (pid, _) = browser.only_launch();
    wait_for_death(pid);
    browser.assert_shared();
}

#[test]
fn own_chrome_parses_on_test_fuzz_and_shrink() {
    let parse = |args: &[&str]| {
        let full = [&["ui-prop-tester", "browser"], args].concat();
        match Cli::try_parse_from(full).expect("parse").command {
            CliCommand::Browser(BrowserCommand::Test(args)) => {
                args.chrome.config(&args.origin, None, false).own_chrome
            }
            CliCommand::Browser(BrowserCommand::Fuzz(args)) => {
                args.chrome.config(&args.origin, None, false).own_chrome
            }
            CliCommand::Browser(BrowserCommand::Shrink(args)) => args.own_chrome,
            other => panic!("unexpected command {other:?}"),
        }
    };
    for args in [
        &["test", ORIGIN][..],
        &["fuzz", ORIGIN],
        &["shrink", "--trace", "a", "--output-path", "b"],
    ] {
        assert!(parse(&[args, &["--own-chrome"]].concat()), "{args:?}");
    }
}

#[test]
fn settings_recorded_without_own_chrome_still_read() {
    assert!(!settings().own_chrome);
}

#[test]
fn browser_commands_share_one_process_local_browser_and_stop_it() {
    for kind in ["test", "fuzz", "shrink"] {
        let browser = MockBrowser::start();
        let (_, output) = run(&mut browser_run(kind, &browser, true));
        let launches = browser.launches();
        assert_eq!(launches.len(), 1, "{kind}: {output}");
        assert!(launches[0].1.contains("--headless"), "{kind}: {launches:?}");
        assert!(!alive(launches[0].0), "{kind} leaves its browser");
        browser.assert_shared();
    }
}

#[test]
fn browser_commands_take_own_chrome_from_the_flag_and_the_environment() {
    for kind in ["test", "fuzz", "shrink"] {
        let flagged = MockBrowser::start();
        run(browser_run(kind, &flagged, false).arg("--own-chrome"));
        flagged.assert_dedicated();
        let exported = MockBrowser::start();
        run(browser_run(kind, &exported, false).env("UI_PROP_TESTER_OWN_CHROME", "1"));
        exported.assert_dedicated();
        let disabled = MockBrowser::start();
        run(browser_run(kind, &disabled, false).env("UI_PROP_TESTER_OWN_CHROME", "0"));
        disabled.assert_shared();
    }
}

#[test]
fn the_command_reads_the_endpoint_variable() {
    let browser = MockBrowser::start();
    let horch = Horch::new("exit 3");
    run(tool(&["browser", "test", "--actions-max", "1", ORIGIN])
        .current_dir(browser.directory.path())
        .env("PATH", horch.search_path())
        .env("HORCH_BROWSER_ENDPOINT", &browser.url));
    assert_eq!(horch.calls(), "");
    browser.assert_shared();
}

#[test]
fn the_command_finds_horch_on_the_path_and_surfaces_its_failure() {
    let horch = Horch::new("echo 'no Chrome on this machine' >&2\nexit 7");
    let (code, output) = run(tool(&["browser", "test", ORIGIN])
        .current_dir(horch.directory.path())
        .env("PATH", horch.search_path())
        .env("HORCH_BROWSER_ENDPOINT", ""));
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("no Chrome on this machine"), "{output}");
    assert_eq!(horch.calls(), "browser endpoint\n");
}

#[test]
fn one_real_process_local_chrome_runs_without_horch_and_leaves_no_profile() {
    let ci = std::env::var_os("CI").is_some();
    let enabled = std::env::var("UI_PROP_TESTER_BROWSER_TESTS").as_deref() == Ok("1");
    if (ci && !enabled) || find_chrome(None).is_none() {
        eprintln!("skipping the real Chrome test");
        return;
    }
    let directory = tempfile::tempdir().expect("a directory");
    let page = directory.path().join("page.html");
    fs::write(
        &page,
        "<!doctype html><title>fixture</title><button>go</button>",
    )
    .unwrap();
    let temporary = directory.path().join("temporary");
    fs::create_dir(&temporary).expect("a temporary directory");
    let horch = Horch::new("exit 3");
    let (code, output) = run(tool(&["browser", "test", "--actions-max", "1"])
        .arg("--output-path")
        .arg(directory.path().join("out.trace"))
        .arg(&page)
        .env("PATH", horch.search_path())
        .env("TMPDIR", &temporary)
        .env("UI_PROP_TESTER_NO_HORCH", "1"));
    assert_eq!(code, 0, "{output}");
    assert_eq!(horch.calls(), "");
    let left: Vec<_> = fs::read_dir(&temporary)
        .expect("list the temporary directory")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("ui-prop-tester-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_headless_shell_comes_from_horch_browser_binary() {
    let horch = Horch::new("echo /fleet/browser-bin/chrome-headless-shell");
    let found = headless_shell(&horch.path());
    assert_eq!(
        found,
        Some(PathBuf::from("/fleet/browser-bin/chrome-headless-shell"))
    );
    assert_eq!(horch.calls(), "browser binary\n");
}

#[test]
fn a_failing_or_missing_horch_gives_no_headless_shell() {
    let failing = Horch::new("echo 'cannot install' >&2\nexit 1");
    assert_eq!(headless_shell(&failing.path()), None);
    assert_eq!(headless_shell(Path::new("/missing/horch")), None);
}

#[test]
fn own_chrome_launches_the_binary_that_horch_prints() {
    let browser = MockBrowser::start();
    let horch = Horch::new(&format!("echo '{}'", browser.chrome().display()));
    run(own_chrome_run(&browser).env("PATH", horch.search_path()));
    assert_eq!(horch.calls(), "browser binary\n");
    browser.only_launch();
    browser.assert_dedicated();
}

#[test]
fn an_explicit_chrome_comes_before_horch_browser_binary() {
    let browser = MockBrowser::start();
    let horch = Horch::new("echo /missing/chrome-headless-shell");
    run(own_chrome_run(&browser)
        .arg("--chrome")
        .arg(browser.chrome())
        .env("PATH", horch.search_path()));
    assert_eq!(horch.calls(), "");
    browser.only_launch();
}

fn own_chrome_run(browser: &MockBrowser) -> Command {
    let output = browser.path("out.trace");
    let mut command = tool(&["browser", "test", "--own-chrome", "--actions-max", "1"]);
    command
        .arg("--output-path")
        .arg(output)
        .arg(ORIGIN)
        .current_dir(browser.directory.path());
    command
}
