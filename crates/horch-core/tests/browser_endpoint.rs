use std::collections::{BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use horch_core::browser::endpoint::{ensure, status, EndpointError, EndpointOptions};
use horch_core::browser::{
    http, install, BrowserPaths, BrowserRuntime, BrowserState, ChromeExit, ChromeProcess, DevTools,
    LaunchSpec,
};
use horch_core::ids::WorkspaceId;
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::sweep;
use horch_core::workspace::testing::FakeWorkspace;

const WS_PATH: &str = "/devtools/browser/abc-123";
const FIVE_SECONDS: Duration = Duration::from_secs(5);

type Responder = dyn Fn(&str) -> Vec<u8> + Send + Sync;

struct MockServer {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start(respond: Arc<Responder>) -> MockServer {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                answer(stream.unwrap(), &*respond);
            }
        });
        MockServer {
            port,
            stop,
            thread: Some(thread),
        }
    }

    fn chrome(path: &'static str) -> MockServer {
        let slot = Arc::new(AtomicUsize::new(0));
        let port = slot.clone();
        let server = MockServer::start(Arc::new(move |request| {
            chrome_reply(request, port.load(Ordering::SeqCst), path)
        }));
        slot.store(usize::from(server.port), Ordering::SeqCst);
        server
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        self.thread.take().unwrap().join().unwrap();
    }
}

fn answer(mut stream: TcpStream, respond: &Responder) {
    stream.set_read_timeout(Some(FIVE_SECONDS)).unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let head = String::from_utf8(head).unwrap();
    let path = head.split(' ').nth(1).unwrap_or_default();
    let reply = respond(path);
    let keep_open = reply.windows(15).any(|w| w == b"Content-Length:");
    if stream.write_all(&reply).is_ok() && keep_open {
        let _ = stream.read(&mut byte);
    }
}

fn ok(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn chrome_reply(request: &str, port: usize, path: &str) -> Vec<u8> {
    match request {
        "/json/version" => ok(&format!(
            r#"{{"Browser":"Mock/1","webSocketDebuggerUrl":"ws://127.0.0.1:{port}{path}"}}"#
        )),
        "/json/list" => ok(
            r#"[{"type":"page","url":"about:blank"},{"type":"page","url":"http://x/"},{"type":"worker"}]"#,
        ),
        _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
    }
}

fn dead_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.local_addr().unwrap().port()
}

#[derive(Clone, Copy)]
enum Launch {
    Ready,
    Hang,
    Exit(i32),
    ExitBesideLiveChrome(i32),
}

struct FakeRuntime {
    paths: BrowserPaths,
    script: Mutex<VecDeque<Launch>>,
    launches: Mutex<Vec<LaunchSpec>>,
    port_file_at_spawn: Mutex<Vec<bool>>,
    servers: Mutex<Vec<MockServer>>,
    living: Mutex<BTreeSet<u32>>,
    epoch: Instant,
    skipped: Mutex<Duration>,
    kills: Arc<AtomicUsize>,
}

impl FakeRuntime {
    fn new(paths: &BrowserPaths, script: &[Launch]) -> FakeRuntime {
        FakeRuntime {
            paths: paths.clone(),
            script: Mutex::new(script.iter().copied().collect()),
            launches: Mutex::default(),
            port_file_at_spawn: Mutex::default(),
            servers: Mutex::default(),
            living: Mutex::default(),
            epoch: Instant::now(),
            skipped: Mutex::default(),
            kills: Arc::default(),
        }
    }

    fn launch_count(&self) -> usize {
        self.launches.lock().unwrap().len()
    }

    fn start_chrome(&self) {
        let server = MockServer::chrome(WS_PATH);
        write_port_file(&self.paths, server.port, WS_PATH);
        self.servers.lock().unwrap().push(server);
    }
}

impl BrowserRuntime for FakeRuntime {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String> {
        http::get(port, path, FIVE_SECONDS)
    }

    fn spawn(&self, spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>> {
        let launch = self.script.lock().unwrap().pop_front();
        self.port_file_at_spawn
            .lock()
            .unwrap()
            .push(self.paths.port_file().exists());
        let mut launches = self.launches.lock().unwrap();
        launches.push(spec.clone());
        let launch = launch.expect("the fake has no more launches");
        if matches!(launch, Launch::Ready | Launch::ExitBesideLiveChrome(_)) {
            self.start_chrome();
        }
        let exit = match launch {
            Launch::Exit(code) | Launch::ExitBesideLiveChrome(code) => Some(code),
            Launch::Ready | Launch::Hang => None,
        };
        Ok(Box::new(FakeProcess {
            pid: 4000 + u32::try_from(launches.len()).unwrap(),
            exit,
            kills: self.kills.clone(),
        }))
    }

    fn start_time(&self, pid: u32) -> Option<u64> {
        Some(u64::from(pid) * 10)
    }

    fn is_same(&self, pid: u32, started: u64) -> bool {
        self.living.lock().unwrap().contains(&pid) && started == u64::from(pid) * 10
    }

    fn now(&self) -> Instant {
        self.epoch + *self.skipped.lock().unwrap()
    }

    fn sleep(&self, time: Duration) {
        *self.skipped.lock().unwrap() += time;
    }
}

struct FakeProcess {
    pid: u32,
    exit: Option<i32>,
    kills: Arc<AtomicUsize>,
}

impl ChromeProcess for FakeProcess {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn exited(&mut self) -> std::io::Result<Option<ChromeExit>> {
        Ok(self.exit.map(|code| ChromeExit { code: Some(code) }))
    }

    fn kill(&mut self) {
        self.kills.fetch_add(1, Ordering::SeqCst);
    }
}

struct World {
    _tmp: tempfile::TempDir,
    ctx: RuntimeContext,
    paths: BrowserPaths,
}

impl World {
    fn new() -> World {
        World::in_fleet(None)
    }

    fn in_fleet(fleet: Option<&str>) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let chrome = tmp.path().join("fake-chrome");
        let mut env = MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_BROWSER_CHROME", &chrome.to_string_lossy());
        if let Some(fleet) = fleet {
            env = env.with("HORCH_WORKSPACE_ID", fleet);
        }
        std::fs::write(&chrome, "").unwrap();
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let fleet = fleet.map(|f| WorkspaceId::new(f).unwrap());
        let paths = BrowserPaths::new(&state, fleet.as_ref());
        World {
            _tmp: tmp,
            ctx,
            paths,
        }
    }

    fn runtime(&self, script: &[Launch]) -> FakeRuntime {
        FakeRuntime::new(&self.paths, script)
    }

    fn state(&self) -> BrowserState {
        serde_json::from_slice(&std::fs::read(self.paths.state_file()).unwrap()).unwrap()
    }

    fn record(&self, pid: u32, port: u16) {
        let state = BrowserState {
            pid: Some(pid),
            started: Some(u64::from(pid) * 10),
            port,
            ws_url: format!("ws://127.0.0.1:{port}{WS_PATH}"),
            profile: self.paths.profile(),
            launched_at: "2026-12-01T00:00:00Z".to_string(),
            idle_timeout_secs: 600,
        };
        std::fs::create_dir_all(self.paths.root()).unwrap();
        std::fs::write(self.paths.state_file(), serde_json::to_vec(&state).unwrap()).unwrap();
    }
}

fn write_port_file(paths: &BrowserPaths, port: u16, path: &str) {
    std::fs::create_dir_all(paths.profile()).unwrap();
    std::fs::write(paths.port_file(), format!("{port}\n{path}")).unwrap();
}

fn options() -> EndpointOptions {
    EndpointOptions::default()
}

fn endpoint_error(error: &anyhow::Error) -> &EndpointError {
    error
        .downcast_ref::<EndpointError>()
        .unwrap_or_else(|| panic!("{error:#}"))
}

#[test]
fn a_port_file_is_a_port_and_a_browser_path() {
    let parsed = DevTools::parse("9222\n/devtools/browser/abc").unwrap();
    assert_eq!(parsed.port, 9222);
    assert_eq!(parsed.ws_url(), "ws://127.0.0.1:9222/devtools/browser/abc");
    assert_eq!(parsed.http_url(), "http://127.0.0.1:9222");
    assert_eq!(
        DevTools::parse("9222\r\n/devtools/browser/abc\r\n"),
        Some(parsed)
    );
}

#[test]
fn a_malformed_port_file_is_refused() {
    for raw in [
        "",
        "9222",
        "9222\n",
        "0\n/devtools/browser/abc",
        "70000\n/devtools/browser/abc",
        "x\n/devtools/browser/abc",
        "9222\ndevtools/browser/abc",
        "9222\n/devtools/page/abc",
        "9222\n/devtools/browser/a b",
    ] {
        assert_eq!(DevTools::parse(raw), None, "{raw:?}");
    }
}

fn fleet_runtime(ctx: &RuntimeContext) -> FakeRuntime {
    let paths = BrowserPaths::new(&ctx.paths.state_root, ctx.herdr.workspace.as_ref());
    FakeRuntime::new(&paths, &[Launch::Ready])
}

fn in_fleet(ctx: &RuntimeContext, fleet: &str) -> RuntimeContext {
    ctx.in_workspace(Some(WorkspaceId::new(fleet).unwrap()))
}

#[test]
fn two_fleets_get_two_profiles_and_two_endpoints() {
    let w = World::new();
    let (a, b) = (in_fleet(&w.ctx, "wa"), in_fleet(&w.ctx, "wb"));
    let (runtime_a, runtime_b) = (fleet_runtime(&a), fleet_runtime(&b));

    let found_a = ensure(&a, &runtime_a, &options()).unwrap();
    let found_b = ensure(&b, &runtime_b, &options()).unwrap();
    let again_a = ensure(&a, &runtime_a, &options()).unwrap();

    let browser = w.ctx.paths.state_root.join("browser");
    assert_eq!(found_a.profile, browser.join("fleets/wa/profile"));
    assert_eq!(found_b.profile, browser.join("fleets/wb/profile"));
    assert_ne!(found_a.ws_url, found_b.ws_url);
    assert!(found_a.launched && found_b.launched);
    assert_eq!(again_a.ws_url, found_a.ws_url);
    assert_eq!((runtime_a.launch_count(), runtime_b.launch_count()), (1, 1));
}

#[test]
fn a_caller_without_a_workspace_uses_the_local_instance() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    let local = w.ctx.paths.state_root.join("browser/local");
    assert_eq!(w.paths.root(), local);
    assert_eq!(found.profile, local.join("profile"));
    assert!(local.join("state.json").exists());
}

#[test]
fn a_path_like_workspace_id_stays_inside_the_fleets_folder() {
    let state = Path::new("/state");
    let fleet = WorkspaceId::new("../a/b").unwrap();

    let paths = BrowserPaths::new(state, Some(&fleet));

    assert_eq!(paths.root(), Path::new("/state/browser/fleets/___a_b"));
}

#[test]
fn a_live_chrome_is_returned_without_the_start_lock() {
    let w = World::new();
    let chrome = MockServer::chrome(WS_PATH);
    write_port_file(&w.paths, chrome.port, WS_PATH);
    w.record(77, chrome.port);
    std::fs::create_dir_all(w.paths.start_lock()).unwrap();
    let runtime = w.runtime(&[]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    assert_eq!(
        found.ws_url,
        format!("ws://127.0.0.1:{}{WS_PATH}", chrome.port)
    );
    assert_eq!((found.pid, found.launched), (Some(77), false));
    assert_eq!(runtime.launch_count(), 0);
    let touched = std::fs::read_to_string(w.paths.activity()).unwrap();
    assert!(horch_core::clock::parse(&touched).is_some(), "{touched:?}");
}

#[test]
fn a_dead_port_is_replaced_and_its_port_file_is_gone_before_the_spawn() {
    let w = World::new();
    write_port_file(&w.paths, dead_port(), WS_PATH);
    assert_replaced(&w);
}

#[test]
fn a_port_that_another_http_server_reused_is_replaced() {
    let w = World::new();
    let other = MockServer::start(Arc::new(|_| ok(r#"{"hello":"world"}"#)));
    write_port_file(&w.paths, other.port, WS_PATH);
    assert_replaced(&w);
}

#[test]
fn a_port_that_answers_for_another_browser_path_is_replaced() {
    let w = World::new();
    let other = MockServer::chrome("/devtools/browser/other");
    write_port_file(&w.paths, other.port, WS_PATH);
    assert_replaced(&w);
}

fn assert_replaced(w: &World) {
    let stale = std::fs::read_to_string(w.paths.port_file()).unwrap();
    let runtime = w.runtime(&[Launch::Ready]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    assert!(found.launched);
    assert_eq!(*runtime.port_file_at_spawn.lock().unwrap(), vec![false]);
    let fresh = std::fs::read_to_string(w.paths.port_file()).unwrap();
    assert_ne!(stale, fresh);
    assert_eq!(
        found.ws_url,
        DevTools::parse(&fresh).unwrap().ws_url(),
        "the returned address is the new Chrome"
    );
}

#[test]
fn a_launch_writes_state_and_activity_and_releases_the_lock() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    let state = w.state();
    assert_eq!((state.pid, state.started), (Some(4001), Some(40010)));
    assert_eq!((state.port, &state.ws_url), (found.port, &found.ws_url));
    assert_eq!(state.profile, w.paths.profile());
    assert_eq!(state.idle_timeout_secs, 600);
    assert!(horch_core::clock::parse(&state.launched_at).is_some());
    assert!(w.paths.activity().is_file());
    assert!(!w.paths.start_lock().exists());
}

#[test]
fn an_idle_timeout_option_is_recorded_for_the_chrome_it_starts() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);
    let options = EndpointOptions {
        idle_timeout: Some(Duration::from_secs(42)),
        ..options()
    };
    ensure(&w.ctx, &runtime, &options).unwrap();
    assert_eq!(w.state().idle_timeout_secs, 42);
}

#[test]
fn chrome_starts_with_the_launch_contract() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);
    ensure(&w.ctx, &runtime, &options()).unwrap();

    let launches = runtime.launches.lock().unwrap();
    let spec = &launches[0];
    assert!(spec.bin.ends_with("fake-chrome"));
    assert_eq!(spec.log, w.paths.log());
    let profile = format!("--user-data-dir={}", w.paths.profile().display());
    let expected = [
        "--headless",
        "--remote-debugging-port=0",
        &profile,
        "--window-size=1024,768",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        "--disable-renderer-backgrounding",
        "--disable-component-update",
        "--disable-default-apps",
        "--disable-sync",
        "--disable-extensions",
        "--disable-smooth-scrolling",
        "--force-color-profile=srgb",
        "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,DialMediaRouteProvider,MacAppCodeSignClone",
        "--metrics-recording-only",
        "--password-store=basic",
        "--use-mock-keychain",
        "--mute-audio",
        "about:blank",
    ];
    assert_eq!(spec.args, expected);
}

#[test]
fn the_chrome_option_wins_over_the_environment() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);
    let options = EndpointOptions {
        chrome: Some(PathBuf::from("/opt/other-chrome")),
        ..options()
    };
    ensure(&w.ctx, &runtime, &options).unwrap();
    assert_eq!(
        runtime.launches.lock().unwrap()[0].bin,
        Path::new("/opt/other-chrome")
    );
}

#[test]
fn concurrent_calls_start_exactly_one_chrome() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Ready]);
    let gate = std::sync::Barrier::new(8);

    let urls: Vec<String> = std::thread::scope(|s| {
        let calls: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    gate.wait();
                    ensure(&w.ctx, &runtime, &options()).unwrap().ws_url
                })
            })
            .collect();
        calls.into_iter().map(|c| c.join().unwrap()).collect()
    });

    assert_eq!(runtime.launch_count(), 1);
    assert_eq!(urls.iter().collect::<BTreeSet<_>>().len(), 1);
}

#[test]
fn exit_21_returns_the_chrome_that_holds_the_profile() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::ExitBesideLiveChrome(21)]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    assert_eq!((found.pid, found.launched), (None, false));
    assert_eq!(runtime.launch_count(), 1);
    assert_eq!(w.state().pid, None, "the pid of that Chrome is not known");
    assert_eq!(w.state().ws_url, found.ws_url);
}

#[test]
fn exit_21_without_a_live_chrome_fails_after_one_spawn() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Exit(21)]);

    let error = ensure(&w.ctx, &runtime, &options()).unwrap_err();

    assert!(
        matches!(
            endpoint_error(&error),
            EndpointError::Exited { code: Some(21), .. }
        ),
        "{error:#}"
    );
    assert_eq!(runtime.launch_count(), 1);
    assert!(!w.paths.start_lock().exists());
}

#[test]
fn a_crash_at_start_fails_at_once_and_names_the_log() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Exit(1)]);
    let error = ensure(&w.ctx, &runtime, &options()).unwrap_err();
    let EndpointError::Exited { code, log } = endpoint_error(&error) else {
        panic!("{error:#}");
    };
    assert_eq!((*code, log), (Some(1), &w.paths.log()));
}

#[test]
fn a_hung_start_is_killed_after_15_seconds_and_retried() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Hang, Launch::Ready]);

    let found = ensure(&w.ctx, &runtime, &options()).unwrap();

    assert_eq!(found.pid, Some(4002));
    assert_eq!(runtime.kills.load(Ordering::SeqCst), 1);
    let waited = *runtime.skipped.lock().unwrap();
    assert!(
        waited >= Duration::from_secs(15) && waited < Duration::from_secs(16),
        "{waited:?}"
    );
}

#[test]
fn three_hung_starts_fail_and_leave_no_chrome() {
    let w = World::new();
    let runtime = w.runtime(&[Launch::Hang, Launch::Hang, Launch::Hang]);

    let error = ensure(&w.ctx, &runtime, &options()).unwrap_err();

    assert!(
        matches!(
            endpoint_error(&error),
            EndpointError::StartTimeout { attempts: 3, .. }
        ),
        "{error:#}"
    );
    assert_eq!(runtime.kills.load(Ordering::SeqCst), 3);
    assert!(!w.paths.state_file().exists());
}

#[test]
fn a_recorded_chrome_that_runs_but_does_not_answer_keeps_its_port_file() {
    let w = World::new();
    let port = dead_port();
    write_port_file(&w.paths, port, WS_PATH);
    w.record(77, port);
    let runtime = w.runtime(&[]);
    runtime.living.lock().unwrap().insert(77);

    let error = ensure(&w.ctx, &runtime, &options()).unwrap_err();

    assert!(
        matches!(
            endpoint_error(&error),
            EndpointError::Unresponsive { pid: 77 }
        ),
        "{error:#}"
    );
    assert_eq!(runtime.launch_count(), 0);
    assert!(
        w.paths.port_file().exists(),
        "without it nothing could find that Chrome again"
    );
}

#[test]
fn status_of_a_stopped_chrome_creates_nothing() {
    let w = World::new();
    let runtime = w.runtime(&[]);

    let report = status(&w.ctx, &runtime);

    assert!(!report.running);
    assert_eq!((report.pid, report.ws_url), (None, None));
    assert_eq!((report.pages, report.contexts), (None, None));
    assert_eq!(report.profile, w.paths.profile());
    assert_eq!(report.idle_timeout_secs, 600);
    assert_eq!((report.guard.count, report.guard.limit), (None, 3));
    assert!(report.supervisor.is_none());
    assert!(!w.ctx.paths.state_root.exists());
}

#[test]
fn status_of_a_running_chrome_counts_pages_and_takes_no_lock() {
    let w = World::new();
    let chrome = MockServer::chrome(WS_PATH);
    write_port_file(&w.paths, chrome.port, WS_PATH);
    w.record(77, chrome.port);
    let runtime = w.runtime(&[]);
    runtime.living.lock().unwrap().insert(77);

    let report = status(&w.ctx, &runtime);

    assert!(report.running);
    assert_eq!((report.pid, report.pid_alive), (Some(77), Some(true)));
    assert_eq!(report.pages, Some(2));
    assert_eq!(
        report.http_url.as_deref(),
        Some(format!("http://127.0.0.1:{}", chrome.port).as_str())
    );
    assert!(!w.paths.start_lock().exists() && !w.paths.activity().exists());
    assert_eq!(runtime.launch_count(), 0);
}

#[test]
fn status_reports_the_recorded_pid_of_a_chrome_that_died() {
    let w = World::new();
    w.record(77, dead_port());
    let report = status(&w.ctx, &w.runtime(&[]));
    assert!(!report.running);
    assert_eq!((report.pid, report.pid_alive), (Some(77), Some(false)));
}

#[test]
fn status_does_not_give_a_live_chrome_the_pid_of_another() {
    let w = World::new();
    let chrome = MockServer::chrome(WS_PATH);
    write_port_file(&w.paths, chrome.port, WS_PATH);
    w.record(77, dead_port());
    let report = status(&w.ctx, &w.runtime(&[]));
    assert!(report.running);
    assert_eq!((report.pid, report.pid_alive), (None, None));
}

#[test]
fn browser_settings_come_from_the_environment() {
    let env = MapEnv::new("/cwd")
        .with("HORCH_BROWSER_IDLE_TIMEOUT_SECS", "30")
        .with("HORCH_BROWSER_POLL_MS", "20")
        .with("HORCH_BROWSER_GUARD_LIMIT", "7");
    let set = RuntimeContext::from_env(&env).unwrap().settings.browser;
    assert_eq!(set.idle_timeout, Duration::from_secs(30));
    assert_eq!(set.poll, Duration::from_millis(20));
    assert_eq!(set.guard_limit, 7);

    let env = MapEnv::new("/cwd").with("HORCH_BROWSER_POLL_MS", "soon");
    let set = RuntimeContext::from_env(&env).unwrap().settings.browser;
    assert_eq!(set.idle_timeout, Duration::from_secs(600));
    assert_eq!(set.poll, Duration::from_secs(15));
    assert_eq!(set.guard_limit, 3);
}

fn get(server: &MockServer, timeout: Duration) -> std::io::Result<String> {
    http::get(server.port, "/json/version", timeout)
}

#[test]
fn http_reads_a_body_with_and_without_a_length() {
    let sized = MockServer::start(Arc::new(|_| ok("{\"a\":1}")));
    assert_eq!(get(&sized, FIVE_SECONDS).unwrap(), "{\"a\":1}");
    let unsized_body = MockServer::start(Arc::new(|_| b"HTTP/1.1 200 OK\r\n\r\nrest".to_vec()));
    assert_eq!(get(&unsized_body, FIVE_SECONDS).unwrap(), "rest");
}

#[test]
fn http_refuses_what_it_cannot_trust() {
    for reply in [
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        "SSH-2.0-OpenSSH\r\n\r\n",
        "\r\n\r\n",
    ] {
        let server = MockServer::start(Arc::new(move |_| reply.as_bytes().to_vec()));
        let error = get(&server, FIVE_SECONDS).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{reply:?}");
    }
}

#[test]
fn http_refuses_a_body_that_ends_early() {
    let server = MockServer::start(Arc::new(|_| b"HTTP/1.1 200 OK\r\n".to_vec()));
    let error = get(&server, FIVE_SECONDS).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn http_gives_up_on_a_silent_server() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let error = http::get(port, "/json/version", Duration::from_millis(50)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn a_sweep_never_removes_the_browser_directory() {
    let w = World::new();
    let dead = dead_pid();
    let root = w.paths.root();
    let kept = [
        root.join(format!("state.json.tmp.{dead}")),
        w.paths.profile().join(format!("Local State.tmp.{dead}")),
        w.paths.port_file(),
    ];
    let swept = w.ctx.paths.state_root.join(format!("other.tmp.{dead}"));
    for path in kept.iter().chain([&swept]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    let herdr = FakeWorkspace::new();
    let scope = sweep::Scope {
        state_root: &w.ctx.paths.state_root,
        temp_root: None,
    };
    let herd = sweep::Herd {
        listed: Some(BTreeSet::new()),
        client: &herdr,
    };
    let later = SystemTime::now() + Duration::from_secs(30 * 24 * 60 * 60);
    let deadline = Instant::now() + Duration::from_secs(60);
    sweep::scan(scope, &herd, later, deadline).apply(&herdr);

    assert!(!swept.exists(), "a dead temp file elsewhere goes");
    for path in kept {
        assert!(path.exists(), "{} was swept", path.display());
    }
}

fn dead_pid() -> u32 {
    let mut child = std::process::Command::new(if cfg!(windows) { "whoami" } else { "true" })
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

const SHELL_RELATIVE: &str =
    "chrome-headless-shell/mac_arm-200.0.1/chrome-headless-shell-mac-arm64/chrome-headless-shell";

struct Install {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Install {
    fn new() -> Install {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        Install { _tmp: tmp, root }
    }

    fn bin_dir(&self) -> PathBuf {
        self.root.join("state/browser-bin")
    }

    fn shell(&self) -> PathBuf {
        self.bin_dir().join(SHELL_RELATIVE)
    }

    fn env(&self) -> MapEnv {
        MapEnv::new(&self.root)
            .with("HOME", &self.root.join("home").to_string_lossy())
            .with("PATH", &self.root.join("path").to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &self.root.join("state").to_string_lossy(),
            )
            .with(
                "HORCH_BROWSER_MCP_NPX",
                &self.root.join("npx").to_string_lossy(),
            )
    }

    fn ctx(&self) -> RuntimeContext {
        RuntimeContext::from_env(&self.env()).unwrap()
    }

    fn ctx_with_override(&self, path: &Path) -> RuntimeContext {
        let env = self
            .env()
            .with("HORCH_BROWSER_CHROME", &path.to_string_lossy());
        RuntimeContext::from_env(&env).unwrap()
    }

    fn fake_npx(&self, delay: &str, exit: i32) {
        let body = format!(
            "echo \"$*\" >> '{calls}'\nsleep {delay}\n[ {exit} = 0 ] || exit {exit}\n\
             bin=\"$6/{SHELL_RELATIVE}\"\nmkdir -p \"$(dirname \"$bin\")\"\n\
             printf '#!/bin/sh\\n' > \"$bin\"\nchmod 755 \"$bin\"\n\
             echo \"chrome-headless-shell@200.0.1 $bin\"",
            calls = self.root.join("npx.calls").display(),
        );
        write_script(&self.root.join("npx"), &body);
    }

    fn npx_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("npx.calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn put_google_chrome(&self) {
        let app = self
            .root
            .join("home/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        write_script(&app, ":");
        write_script(&self.root.join("path/chrome"), ":");
        write_script(&self.root.join("path/google-chrome"), ":");
    }
}

fn write_script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn binary_error(error: &anyhow::Error) -> String {
    let text = format!("{error:#}");
    assert!(text.contains("HORCH_BROWSER_CHROME"), "{text}");
    assert!(
        text.contains(
            "npx -y @puppeteer/browsers@3.3.3 install chrome-headless-shell@stable --path"
        ),
        "{text}"
    );
    assert_eq!(text.lines().count(), 1, "{text}");
    text
}

#[cfg(unix)]
#[test]
fn the_override_comes_first_and_runs_no_install() {
    let w = Install::new();
    w.fake_npx("0", 0);
    let custom = w.root.join("custom-shell");
    write_script(&custom, ":");
    write_script(&w.shell(), ":");

    let found = install::binary(&w.ctx_with_override(&custom)).unwrap();

    assert_eq!(found, custom);
    assert!(w.npx_calls().is_empty());
}

#[cfg(unix)]
#[test]
fn an_override_that_names_no_file_fails_and_names_both_ways_out() {
    let w = Install::new();
    w.fake_npx("0", 0);
    let missing = w.root.join("no-shell");

    let error = install::binary(&w.ctx_with_override(&missing)).unwrap_err();

    assert!(binary_error(&error).contains("no-shell"));
    assert!(w.npx_calls().is_empty());
}

#[cfg(unix)]
#[test]
fn an_installed_shell_comes_before_an_install() {
    let w = Install::new();
    w.fake_npx("0", 0);
    write_script(&w.shell(), ":");

    assert_eq!(install::binary(&w.ctx()).unwrap(), w.shell());
    assert!(w.npx_calls().is_empty());
}

#[cfg(unix)]
#[test]
fn a_missing_shell_is_installed_with_npx_into_the_state_folder() {
    let w = Install::new();
    w.fake_npx("0", 0);
    w.put_google_chrome();

    let found = install::binary(&w.ctx()).unwrap();

    assert_eq!(found, w.shell());
    let expected = format!(
        "-y @puppeteer/browsers@3.3.3 install chrome-headless-shell@stable --path {}",
        w.bin_dir().display()
    );
    assert_eq!(w.npx_calls(), [expected]);
    assert!(!w.bin_dir().join("install.lock").exists());
}

#[cfg(unix)]
#[test]
fn two_callers_at_once_install_one_time() {
    let w = Install::new();
    w.fake_npx("1", 0);
    let ctx = w.ctx();

    let found: Vec<PathBuf> = std::thread::scope(|s| {
        let callers: Vec<_> = (0..2)
            .map(|_| s.spawn(|| install::binary(&ctx).unwrap()))
            .collect();
        callers.into_iter().map(|c| c.join().unwrap()).collect()
    });

    assert_eq!(found, [w.shell(), w.shell()]);
    assert_eq!(w.npx_calls().len(), 1);
}

#[cfg(unix)]
#[test]
fn a_failed_install_fails_with_one_line_and_leaves_no_lock() {
    let w = Install::new();
    w.fake_npx("0", 3);
    w.put_google_chrome();

    let error = install::binary(&w.ctx()).unwrap_err();

    binary_error(&error);
    assert_eq!(w.npx_calls().len(), 1);
    assert!(!w.bin_dir().join("install.lock").exists());
}

#[cfg(unix)]
#[test]
fn an_install_that_prints_no_binary_fails() {
    let w = Install::new();
    write_script(&w.root.join("npx"), "echo 'nothing installed'");

    binary_error(&install::binary(&w.ctx()).unwrap_err());
}

#[cfg(unix)]
#[test]
fn endpoint_never_starts_google_chrome() {
    let w = Install::new();
    w.fake_npx("0", 0);
    w.put_google_chrome();
    let ctx = w.ctx();
    let runtime = FakeRuntime::new(
        &BrowserPaths::new(&w.root.join("state"), None),
        &[Launch::Ready],
    );

    ensure(&ctx, &runtime, &options()).unwrap();

    let launches = runtime.launches.lock().unwrap();
    assert_eq!(launches[0].bin, w.shell());
    assert!(!launches[0]
        .bin
        .to_string_lossy()
        .contains("Google Chrome.app"));
}
