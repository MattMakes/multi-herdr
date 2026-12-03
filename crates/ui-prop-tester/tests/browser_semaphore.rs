use std::net::{TcpListener, TcpStream};
use std::num::NonZeroUsize;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket};
use ui_prop_tester::browser::endpoint::{Endpoint, EndpointProvider};
use ui_prop_tester::browser::semaphore::{
    parse_limit, ContextSemaphore, DEFAULT_MAX_CONTEXTS, MAX_CONTEXTS_VARIABLE,
};
use ui_prop_tester::browser::{open_within, OpenLimits};
use ui_prop_tester::{BrowserConfig, Driver, DriverError};

const WORKERS: usize = 32;
const LONG: Duration = Duration::from_secs(30);
const SHORT: Duration = Duration::from_secs(2);
const SETTLE: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Contexts {
    live: usize,
    peak: usize,
    created: usize,
}

struct DisposeGate {
    reached: Sender<()>,
    resume: Receiver<()>,
}

struct MockBrowser {
    url: String,
    contexts: Arc<Mutex<Contexts>>,
}

impl MockBrowser {
    fn start(gate: Option<DisposeGate>) -> MockBrowser {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the mock browser");
        let address = listener.local_addr().expect("mock browser address");
        let contexts = Arc::new(Mutex::new(Contexts::default()));
        let gate = Arc::new(Mutex::new(gate));
        let shared = contexts.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (contexts, gate) = (shared.clone(), gate.clone());
                std::thread::spawn(move || serve(stream, &contexts, &gate));
            }
        });
        MockBrowser {
            url: format!("ws://{address}/devtools/browser/mock"),
            contexts,
        }
    }

    fn created(&self) -> usize {
        self.contexts.lock().unwrap().created
    }

    fn assert_all_disposed(&self) {
        assert_eq!(self.contexts.lock().unwrap().live, 0);
    }
}

fn serve(stream: TcpStream, contexts: &Mutex<Contexts>, gate: &Mutex<Option<DisposeGate>>) {
    let Ok(mut socket) = tungstenite::accept(stream) else {
        return;
    };
    while let Ok(message) = socket.read() {
        if let Message::Text(text) = message {
            let request: Value = serde_json::from_str(text.as_str()).expect("a CDP message");
            if !answer(&mut socket, &request, contexts, gate) {
                return;
            }
        }
    }
}

fn answer(
    socket: &mut WebSocket<TcpStream>,
    request: &Value,
    contexts: &Mutex<Contexts>,
    gate: &Mutex<Option<DisposeGate>>,
) -> bool {
    let method = request["method"].as_str().expect("a method");
    match method {
        "Target.createBrowserContext" => count_created(contexts),
        "Target.disposeBrowserContext" => {
            pause(gate);
            contexts.lock().unwrap().live -= 1;
        }
        _ => {}
    }
    let response = json!({"id": request["id"], "result": reply(method)});
    socket.send(Message::text(response.to_string())).is_ok()
}

fn count_created(contexts: &Mutex<Contexts>) {
    let mut contexts = contexts.lock().unwrap();
    contexts.created += 1;
    contexts.live += 1;
    contexts.peak = contexts.peak.max(contexts.live);
}

fn pause(gate: &Mutex<Option<DisposeGate>>) {
    if let Some(gate) = gate.lock().unwrap().take() {
        gate.reached.send(()).expect("report the disposal");
        gate.resume.recv_timeout(LONG).expect("resume the disposal");
    }
}

fn reply(method: &str) -> Value {
    match method {
        "Target.createBrowserContext" => json!({"browserContextId": "context"}),
        "Target.createTarget" => json!({"targetId": "page"}),
        "Target.attachToTarget" => json!({"sessionId": "session"}),
        "Page.getFrameTree" => json!({"frameTree": {"frame": {"id": "frame"}}}),
        _ => json!({}),
    }
}

struct Announced {
    url: String,
    resolved: Sender<()>,
}

impl EndpointProvider for Announced {
    fn resolve(&self, _: &BrowserConfig) -> Result<Endpoint, DriverError> {
        let _ = self.resolved.send(());
        Ok(Endpoint::Shared(self.url.clone()))
    }
}

struct Waiter {
    resolved: Receiver<()>,
    thread: JoinHandle<Result<(), String>>,
}

impl Waiter {
    fn start(url: &str, limits: &OpenLimits) -> Waiter {
        let (sender, resolved) = channel();
        let (url, limits) = (url.to_string(), limits.clone());
        let queue = limits.contexts.clone();
        let thread = std::thread::spawn(move || {
            let endpoints = Announced {
                url,
                resolved: sender,
            };
            open_within(&settings(), &endpoints, &limits)
                .map(drop)
                .map_err(|error| error.to_string())
        });
        let waiter = Waiter { resolved, thread };
        waiter.assert_queued(&queue);
        waiter
    }

    fn assert_queued(&self, queue: &ContextSemaphore) {
        let deadline = Instant::now() + LONG;
        while queue.waiting() == 0 {
            assert!(!self.thread.is_finished(), "the waiter never queued");
            assert!(Instant::now() < deadline, "the waiter never queued");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn assert_still_queued_for(&self, time: Duration) {
        assert_eq!(
            self.resolved.recv_timeout(time),
            Err(RecvTimeoutError::Timeout),
            "the waiter started before a permit was free"
        );
    }

    fn assert_opens(self) {
        self.resolved.recv_timeout(LONG).expect("a free permit");
        assert_eq!(self.thread.join().expect("the waiter finished"), Ok(()));
    }
}

fn settings() -> BrowserConfig {
    serde_json::from_value(json!({
        "origin": "http://127.0.0.1:4321/",
        "headless": true,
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
    }))
    .expect("browser settings")
}

fn limits(contexts: usize, connect_timeout: Duration) -> OpenLimits {
    let limit = NonZeroUsize::new(contexts).expect("a positive limit");
    OpenLimits {
        contexts: ContextSemaphore::new(limit),
        connect_timeout,
    }
}

fn try_open(url: &str, limits: &OpenLimits) -> Result<Box<dyn Driver>, DriverError> {
    let endpoints = Announced {
        url: url.to_string(),
        resolved: channel().0,
    };
    open_within(&settings(), &endpoints, limits)
}

fn open(browser: &MockBrowser, limits: &OpenLimits) -> Box<dyn Driver> {
    try_open(&browser.url, limits).expect("open the mock browser")
}

fn close(mut driver: Box<dyn Driver>, explicitly: bool) {
    if explicitly {
        driver.shutdown().expect("shut down");
    }
}

fn peak_of_workers(limits: &OpenLimits, together: usize) -> usize {
    let browser = MockBrowser::start(None);
    let all_open = Barrier::new(together);
    std::thread::scope(|scope| {
        for worker in 0..WORKERS {
            let (browser, all_open) = (&browser, &all_open);
            scope.spawn(move || {
                let driver = open(browser, limits);
                all_open.wait();
                close(driver, worker % 2 == 0);
            });
        }
    });
    assert_eq!(browser.created(), WORKERS);
    browser.assert_all_disposed();
    let peak = browser.contexts.lock().unwrap().peak;
    peak
}

#[test]
fn thirty_two_workers_share_the_default_limit_of_four_contexts() {
    let default = DEFAULT_MAX_CONTEXTS.get();
    assert_eq!(default, 4);
    assert_eq!(peak_of_workers(&limits(default, LONG), default), 4);
}

#[test]
fn thirty_two_workers_respect_a_custom_limit() {
    assert_eq!(peak_of_workers(&limits(2, LONG), 2), 2);
}

#[test]
fn time_spent_waiting_for_a_permit_does_not_count_against_the_connect_timeout() {
    let browser = MockBrowser::start(None);
    let limits = limits(1, SHORT);
    let first = open(&browser, &limits);
    let waiter = Waiter::start(&browser.url, &limits);
    waiter.assert_still_queued_for(SHORT + SETTLE);
    assert_eq!(browser.created(), 1);
    drop(first);
    waiter.assert_opens();
    browser.assert_all_disposed();
}

fn assert_released_after_disposal(explicitly: bool) {
    let (reached, disposing) = channel();
    let (resume, resumed) = channel();
    let browser = MockBrowser::start(Some(DisposeGate {
        reached,
        resume: resumed,
    }));
    let limits = limits(1, LONG);
    let first = open(&browser, &limits);
    let waiter = Waiter::start(&browser.url, &limits);
    let observer = std::thread::spawn(move || {
        disposing.recv_timeout(LONG).expect("the disposal");
        waiter.assert_still_queued_for(SETTLE);
        resume.send(()).expect("resume the disposal");
        waiter
    });
    close(first, explicitly);
    observer
        .join()
        .expect("a permit held through the disposal")
        .assert_opens();
    browser.assert_all_disposed();
}

#[test]
fn shutdown_releases_the_permit_after_the_context_is_disposed() {
    assert_released_after_disposal(true);
}

#[test]
fn drop_releases_the_permit_after_the_context_is_disposed() {
    assert_released_after_disposal(false);
}

#[test]
fn a_shut_down_driver_holds_no_permit() {
    let browser = MockBrowser::start(None);
    let limits = limits(1, LONG);
    let mut first = open(&browser, &limits);
    first.shutdown().expect("shut down");
    drop(open(&browser, &limits));
    drop(first);
    browser.assert_all_disposed();
}

#[test]
fn a_failed_open_gives_its_permit_back() {
    let browser = MockBrowser::start(None);
    let limits = limits(1, LONG);
    let Err(error) = try_open("not a debugging address", &limits) else {
        panic!("opening a bad address must fail");
    };
    assert!(matches!(error, DriverError::Setup(_)), "{error:?}");
    drop(open(&browser, &limits));
    browser.assert_all_disposed();
}

fn run_with_max_contexts(value: &str) -> (bool, String) {
    let directory = tempfile::tempdir().expect("a trace directory");
    let output = Command::new(env!("CARGO_BIN_EXE_ui-prop-tester"))
        .args(["browser", "test-external", "http://127.0.0.1:1/"])
        .args(["--remote-debugger", "ws://127.0.0.1:1/devtools/browser/x"])
        .arg("--output-path")
        .arg(directory.path().join("run.trace"))
        .env(MAX_CONTEXTS_VARIABLE, value)
        .output()
        .expect("run ui-prop-tester");
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

#[test]
fn an_invalid_limit_in_the_environment_is_a_setup_error() {
    let refusal = "setup failed: UI_PROP_TESTER_MAX_CONTEXTS needs";
    let (success, text) = run_with_max_contexts("0");
    assert!(!success && text.contains(refusal), "{text}");
    let (success, text) = run_with_max_contexts("2");
    assert!(!success && text.contains("cannot connect to"), "{text}");
}

#[test]
fn the_context_limit_is_a_whole_number_of_at_least_one() {
    assert_eq!(parse_limit("1").map(NonZeroUsize::get), Ok(1));
    assert_eq!(parse_limit(" 12 ").map(NonZeroUsize::get), Ok(12));
    for value in ["", "0", "-1", "2.5", "many"] {
        let error = parse_limit(value).unwrap_err();
        assert_eq!(
            error,
            format!(
                "UI_PROP_TESTER_MAX_CONTEXTS needs a whole number of at least 1, not '{value}'"
            )
        );
    }
}
