use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket};
use ui_prop_tester::browser;
use ui_prop_tester::browser::endpoint::{Endpoint, EndpointProvider};
use ui_prop_tester::browser::open_with;
use ui_prop_tester::{BrowserConfig, Driver, DriverError};

const CONTEXT: &str = "context-1";
const ORIGIN: &str = "http://127.0.0.1:4321";
const DOWNLOAD_FRAME: &str = "download-frame";
const OTHER_FRAME: &str = "other-frame";

struct Call {
    method: String,
    params: Value,
    session: Option<String>,
}

#[derive(Default)]
struct Log {
    calls: Vec<Call>,
    closed_cleanly: bool,
    evaluated_during_load: bool,
}

impl Log {
    fn browser_calls(&self) -> Vec<(&str, Value)> {
        self.calls
            .iter()
            .filter(|call| call.session.is_none())
            .map(|call| (call.method.as_str(), call.params.clone()))
            .collect()
    }

    fn page_methods(&self) -> Vec<&str> {
        self.calls
            .iter()
            .filter(|call| call.session.as_deref() == Some("session-1"))
            .map(|call| call.method.as_str())
            .collect()
    }

    fn params_of(&self, method: &str) -> Vec<&Value> {
        self.calls
            .iter()
            .filter(|call| call.method == method)
            .map(|call| &call.params)
            .collect()
    }

    fn download_path(&self) -> Value {
        self.params_of("Browser.setDownloadBehavior")[0]["downloadPath"].clone()
    }
}

struct MockBrowser {
    url: String,
    server: JoinHandle<Log>,
}

impl MockBrowser {
    fn start() -> MockBrowser {
        MockBrowser::answering(reply)
    }

    fn answering(answer: fn(&str) -> Result<Value, &'static str>) -> MockBrowser {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the mock browser");
        let address = listener.local_addr().expect("mock browser address");
        MockBrowser {
            url: format!("ws://{address}/devtools/browser/mock"),
            server: std::thread::spawn(move || {
                let (stream, _) = listener.accept().expect("accept the driver");
                serve(
                    tungstenite::accept(stream).expect("open the socket"),
                    |socket, _, request| send_reply(socket, request, answer(method(request))),
                )
            }),
        }
    }

    fn log(self) -> Log {
        self.server.join().expect("the mock browser finished")
    }
}

fn serve(
    mut socket: WebSocket<TcpStream>,
    mut answer: impl FnMut(&mut WebSocket<TcpStream>, &mut Log, &Value),
) -> Log {
    let mut log = Log::default();
    while let Ok(message) = socket.read() {
        match message {
            Message::Text(text) => {
                let request: Value = serde_json::from_str(text.as_str()).expect("a CDP message");
                log.calls.push(Call {
                    method: method(&request).to_string(),
                    params: request["params"].clone(),
                    session: request["sessionId"].as_str().map(str::to_string),
                });
                answer(&mut socket, &mut log, &request);
            }
            Message::Close(_) => log.closed_cleanly = true,
            _ => {}
        }
    }
    log
}

fn method(request: &Value) -> &str {
    request["method"].as_str().expect("a method")
}

fn send_reply(socket: &mut WebSocket<TcpStream>, request: &Value, result: Result<Value, &str>) {
    let response = match result {
        Ok(result) => json!({"id": request["id"], "result": result}),
        Err(message) => json!({"id": request["id"], "error": {"message": message}}),
    };
    send_message(socket, response);
}

fn send_message(socket: &mut WebSocket<TcpStream>, message: Value) {
    socket
        .send(Message::text(message.to_string()))
        .expect("send a CDP message");
}

fn serve_download_context(listener: &TcpListener, frame: &'static str) -> JoinHandle<Log> {
    let (stream, _) = listener.accept().expect("accept a context driver");
    stream.set_nodelay(true).expect("disable Nagle");
    std::thread::spawn(move || {
        serve(
            tungstenite::accept(stream).expect("open the context socket"),
            |socket, log, request| answer_download_context(socket, log, request, frame),
        )
    })
}

fn answer_download_context(
    socket: &mut WebSocket<TcpStream>,
    log: &mut Log,
    request: &Value,
    frame: &str,
) {
    let result = match method(request) {
        "Target.createBrowserContext" => Ok(json!({"browserContextId": frame})),
        "Target.createTarget" => Ok(json!({"targetId": frame})),
        "Page.getFrameTree" => Ok(json!({"frameTree": {"frame": {"id": frame}}})),
        "Page.reload" => {
            send_page_event(
                socket,
                "Page.frameStartedLoading",
                json!({"frameId": frame}),
            );
            send_download(socket, "during-load");
            Ok(json!({}))
        }
        "Runtime.evaluate" => {
            if log.params_of("Runtime.evaluate").len() == 1 {
                send_download(socket, "during-settle");
                if frame == DOWNLOAD_FRAME {
                    send_download(socket, "during-load");
                }
            }
            Ok(json!({"result": {"value": {}}}))
        }
        method => reply(method),
    };
    send_reply(socket, request, result);
    if method(request) == "Page.reload" {
        finish_mock_navigation(socket, log, frame);
    }
}

fn send_download(socket: &mut WebSocket<TcpStream>, guid: &str) {
    send_message(
        socket,
        json!({
            "method": "Browser.downloadWillBegin",
            "params": {
                "guid": guid, "frameId": DOWNLOAD_FRAME, "url": format!("{ORIGIN}/{guid}"),
                "suggestedFilename": guid,
            }
        }),
    );
    send_message(
        socket,
        json!({
            "method": "Browser.downloadProgress",
            "params": {"guid": guid, "state": "completed"}
        }),
    );
}

fn send_page_event(socket: &mut WebSocket<TcpStream>, method: &str, params: Value) {
    send_message(
        socket,
        json!({"method": method, "sessionId": "session-1", "params": params}),
    );
}

fn finish_mock_navigation(socket: &mut WebSocket<TcpStream>, log: &mut Log, frame: &str) {
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(250)))
        .unwrap();
    log.evaluated_during_load = match socket.get_ref().peek(&mut [0]) {
        Ok(1) => true,
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => false,
        other => panic!("expected a command or timeout, got {other:?}"),
    };
    socket.get_ref().set_read_timeout(None).unwrap();
    send_page_event(
        socket,
        "Page.frameNavigated",
        json!({"frame": {"id": frame}}),
    );
    send_page_event(
        socket,
        "Page.frameStoppedLoading",
        json!({"frameId": frame}),
    );
}

#[test]
fn a_download_does_not_affect_another_browser_context() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the mock browser");
    let url = format!(
        "ws://{}/devtools/browser/mock",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        let owner = serve_download_context(&listener, DOWNLOAD_FRAME);
        let other = serve_download_context(&listener, OTHER_FRAME);
        owner.join().unwrap();
        other.join().unwrap()
    });
    let mut owner =
        open_with(&settings(), &SharedBrowser(&url)).expect("open the download context");
    let mut other = open_with(&settings(), &SharedBrowser(&url)).expect("open the other context");

    let owner_state = owner
        .apply(&json!({"kind": "wait", "ms": 0}))
        .unwrap()
        .state;
    let other_state = other.apply(&json!({"kind": "reload"})).unwrap().state;
    drop(owner);
    drop(other);
    let log = server.join().unwrap();

    let download = &owner_state["downloads"][0];
    assert_eq!(download["suggested_filename"], "during-settle");
    assert_eq!(download["state"], "completed");
    assert_eq!(
        (other_state["downloads"].clone(), log.evaluated_during_load),
        (json!([]), false),
        "the other driver must keep loading and ignore the foreign downloads"
    );
    assert_eq!(
        log.params_of("Runtime.evaluate").len(),
        2,
        "one settle barrier and one capture"
    );
}

fn reply(method: &str) -> Result<Value, &'static str> {
    Ok(match method {
        "Target.getTargets" => json!({"targetInfos": [
            {"targetId": "existing-page", "type": "page", "url": format!("{ORIGIN}/")},
        ]}),
        "Target.createBrowserContext" => json!({"browserContextId": CONTEXT}),
        "Target.createTarget" => json!({"targetId": "new-page"}),
        "Target.attachToTarget" => json!({"sessionId": "session-1"}),
        "Page.getFrameTree" => json!({"frameTree": {"frame": {"id": "frame-1"}}}),
        _ => json!({}),
    })
}

fn reply_without_create_target(method: &str) -> Result<Value, &'static str> {
    match method {
        "Target.createTarget" => Err("no page for you"),
        _ => reply(method),
    }
}

fn reply_without_create_context(method: &str) -> Result<Value, &'static str> {
    match method {
        "Target.createBrowserContext" => Err("no context for you"),
        _ => reply(method),
    }
}

fn reply_without_context_id(method: &str) -> Result<Value, &'static str> {
    match method {
        "Target.createBrowserContext" => Ok(json!({})),
        _ => reply(method),
    }
}

fn reply_without_download_behavior(method: &str) -> Result<Value, &'static str> {
    match method {
        "Browser.setDownloadBehavior" => Err("no downloads for you"),
        _ => reply(method),
    }
}

fn settings() -> BrowserConfig {
    serde_json::from_value(json!({
        "origin": format!("{ORIGIN}/"),
        "headless": true,
        "no_sandbox": false,
        "width": 800,
        "height": 600,
        "device_scale_factor": 1.0,
        "grant_permissions": ["clipboard-read"],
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

fn external(browser: &MockBrowser, create_target: bool) -> BrowserConfig {
    let mut settings = settings();
    settings.remote_debugger = Some(browser.url.clone());
    settings.create_target = create_target;
    settings
}

struct SharedBrowser<'a>(&'a str);

impl EndpointProvider for SharedBrowser<'_> {
    fn resolve(&self, _: &BrowserConfig) -> Result<Endpoint, DriverError> {
        Ok(Endpoint::Shared(self.0.to_string()))
    }
}

fn open_shared(browser: &MockBrowser) -> Box<dyn Driver> {
    open_with(&settings(), &SharedBrowser(&browser.url)).expect("open the shared browser")
}

fn open_failure(browser: &MockBrowser) -> String {
    match open_with(&settings(), &SharedBrowser(&browser.url)) {
        Err(DriverError::Setup(message)) => message,
        Err(other) => panic!("expected a setup error, got {other:?}"),
        Ok(_) => panic!("opening the shared browser must fail"),
    }
}

fn permission_call(name: &str, context: Option<&str>) -> (&'static str, Value) {
    let params = json!({"permissions": [name], "origin": ORIGIN});
    ("Browser.grantPermissions", scoped(params, context))
}

fn scoped(mut params: Value, context: Option<&str>) -> Value {
    if let Some(context) = context {
        params["browserContextId"] = json!(context);
    }
    params
}

fn configure_calls(log: &Log, context: Option<&str>) -> Vec<(&'static str, Value)> {
    let mut calls: Vec<_> = [
        "localNetworkAccess",
        "localNetwork",
        "loopbackNetwork",
        "clipboardRead",
    ]
    .into_iter()
    .map(|name| permission_call(name, context))
    .collect();
    let downloads = json!({
        "behavior": "allow",
        "downloadPath": log.download_path(),
        "eventsEnabled": true,
    });
    calls.push(("Browser.setDownloadBehavior", scoped(downloads, context)));
    calls.push(("Target.setDiscoverTargets", json!({"discover": true})));
    calls
}

fn attach_call(target: &str) -> (&'static str, Value) {
    (
        "Target.attachToTarget",
        json!({"targetId": target, "flatten": true}),
    )
}

fn dispose_call() -> (&'static str, Value) {
    (
        "Target.disposeBrowserContext",
        json!({"browserContextId": CONTEXT}),
    )
}

fn isolated_calls(log: &Log) -> Vec<(&'static str, Value)> {
    let mut calls = vec![
        (
            "Target.createBrowserContext",
            json!({"disposeOnDetach": true}),
        ),
        (
            "Target.createTarget",
            json!({"url": "about:blank", "browserContextId": CONTEXT}),
        ),
        attach_call("new-page"),
    ];
    calls.extend(configure_calls(log, Some(CONTEXT)));
    calls.push(dispose_call());
    calls
}

fn in_place_calls(log: &Log) -> Vec<(&'static str, Value)> {
    let mut calls = vec![
        ("Target.getTargets", json!({})),
        attach_call("existing-page"),
    ];
    calls.extend(configure_calls(log, None));
    calls.push(("Target.detachFromTarget", json!({"sessionId": "session-1"})));
    calls.push((
        "Browser.setDownloadBehavior",
        json!({"behavior": "default"}),
    ));
    calls
}

fn assert_isolated_session(log: &Log) {
    assert_eq!(log.browser_calls(), isolated_calls(log));
    assert_eq!(log.page_methods().last(), Some(&"Page.getFrameTree"));
    assert!(log.closed_cleanly, "the driver must close the socket");
    let downloads = PathBuf::from(log.download_path().as_str().expect("a download path"));
    assert!(!downloads.exists(), "{} remains", downloads.display());
}

fn assert_nothing_disruptive(log: &Log) {
    assert!(log.params_of("Browser.close").is_empty());
    for params in log.params_of("Browser.setDownloadBehavior") {
        assert_eq!(params["browserContextId"], CONTEXT, "{params}");
    }
    assert!(log.closed_cleanly, "the driver must close the socket");
}

#[test]
fn shared_mode_scopes_every_call_to_its_own_context_and_disposes_it_on_shutdown() {
    let browser = MockBrowser::start();
    let mut driver = open_shared(&browser);
    driver.shutdown().expect("shut down");
    drop(driver);
    assert_isolated_session(&browser.log());
}

#[test]
fn shared_mode_disposes_its_context_on_drop() {
    let browser = MockBrowser::start();
    drop(open_shared(&browser));
    assert_isolated_session(&browser.log());
}

#[test]
fn shared_mode_ignores_the_remote_debugger_of_the_config() {
    let browser = MockBrowser::start();
    let mut settings = settings();
    settings.remote_debugger = Some("http://127.0.0.1:1".into());
    drop(open_with(&settings, &SharedBrowser(&browser.url)).expect("open the shared browser"));
    assert_isolated_session(&browser.log());
}

#[test]
fn shared_mode_disposes_its_context_when_creating_the_page_fails() {
    let browser = MockBrowser::answering(reply_without_create_target);
    let message = open_failure(&browser);
    let log = browser.log();
    assert!(message.starts_with("creating a page: "), "{message}");
    assert_nothing_disruptive(&log);
    assert_eq!(log.browser_calls().last(), Some(&dispose_call()));
}

#[test]
fn shared_mode_disposes_its_context_when_configuring_the_page_fails() {
    let browser = MockBrowser::answering(reply_without_download_behavior);
    let message = open_failure(&browser);
    let log = browser.log();
    assert!(message.starts_with("routing downloads: "), "{message}");
    assert_nothing_disruptive(&log);
    assert_eq!(log.browser_calls().last(), Some(&dispose_call()));
}

#[test]
fn shared_mode_touches_nothing_when_the_browser_refuses_a_context() {
    let browser = MockBrowser::answering(reply_without_create_context);
    let message = open_failure(&browser);
    let log = browser.log();
    assert!(
        message.starts_with("creating a browser context: "),
        "{message}"
    );
    assert_nothing_disruptive(&log);
    assert_eq!(log.calls.len(), 1);
}

#[test]
fn shared_mode_refuses_a_context_without_an_id() {
    let browser = MockBrowser::answering(reply_without_context_id);
    let message = open_failure(&browser);
    let log = browser.log();
    assert_eq!(message, "the new browser context has no id");
    assert_nothing_disruptive(&log);
    assert_eq!(log.calls.len(), 1);
}

#[test]
fn test_external_with_create_target_uses_and_disposes_an_isolated_context() {
    let browser = MockBrowser::start();
    let mut driver = browser::open(&external(&browser, true)).expect("open the external browser");
    driver.shutdown().expect("shut down");
    drop(driver);
    assert_isolated_session(&browser.log());
}

#[test]
fn test_external_without_create_target_attaches_in_place() {
    let browser = MockBrowser::start();
    let mut driver = browser::open(&external(&browser, false)).expect("open the external browser");
    driver.shutdown().expect("shut down");
    drop(driver);
    let log = browser.log();
    assert_eq!(log.browser_calls(), in_place_calls(&log));
    assert!(log.page_methods().ends_with(&[
        "Fetch.disable",
        "Emulation.clearDeviceMetricsOverride",
        "Debugger.disable",
    ]));
    assert!(log.closed_cleanly, "the driver must close the socket");
}
