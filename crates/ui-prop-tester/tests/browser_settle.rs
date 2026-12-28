use std::net::{TcpListener, TcpStream};
use std::thread::JoinHandle;

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket};
use ui_prop_tester::browser::endpoint::{Endpoint, EndpointProvider};
use ui_prop_tester::browser::open_with;
use ui_prop_tester::{BrowserConfig, DriverError};

const ORIGIN: &str = "http://127.0.0.1:4321/";
const SESSION: &str = "session-1";
const FRAME: &str = "page-1";

#[derive(Clone, Copy, PartialEq)]
enum Late {
    AfterTheCaptureReply,
    BeforeTheScreenshotReply,
}

struct SharedBrowser<'a>(&'a str);

impl EndpointProvider for SharedBrowser<'_> {
    fn resolve(&self, _: &BrowserConfig) -> Result<Endpoint, DriverError> {
        Ok(Endpoint::Shared(self.0.to_string()))
    }
}

struct FakeBrowser {
    url: String,
    server: JoinHandle<()>,
}

impl FakeBrowser {
    fn start(late: Late) -> FakeBrowser {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the fake browser");
        let address = listener.local_addr().expect("fake browser address");
        FakeBrowser {
            url: format!("ws://{address}/devtools/browser/fake"),
            server: std::thread::spawn(move || {
                let (stream, _) = listener.accept().expect("accept the driver");
                let socket = tungstenite::accept(stream).expect("open the socket");
                Page::new(late).serve(socket);
            }),
        }
    }

    fn finish(self) {
        self.server.join().expect("the fake browser finished");
    }
}

struct Page {
    late: Late,
    captures: usize,
    screenshots: usize,
}

impl Page {
    fn new(late: Late) -> Page {
        Page {
            late,
            captures: 0,
            screenshots: 0,
        }
    }

    fn serve(mut self, mut socket: WebSocket<TcpStream>) {
        while let Ok(message) = socket.read() {
            let Message::Text(text) = message else {
                continue;
            };
            let request: Value = serde_json::from_str(text.as_str()).expect("a CDP message");
            for message in self.answer(&request) {
                socket
                    .send(Message::text(message.to_string()))
                    .expect("answer the driver");
            }
        }
    }

    fn answer(&mut self, request: &Value) -> Vec<Value> {
        let method = request["method"].as_str().expect("a method");
        let reply = json!({"id": request["id"], "result": result(method, &request["params"])});
        match method {
            "Runtime.evaluate" if is_capture(&request["params"]) => {
                self.captures += 1;
                self.after(Late::AfterTheCaptureReply, self.captures, reply)
            }
            "Page.captureScreenshot" => {
                self.screenshots += 1;
                self.before(Late::BeforeTheScreenshotReply, self.screenshots, reply)
            }
            _ => vec![reply],
        }
    }

    fn after(&self, place: Late, count: usize, reply: Value) -> Vec<Value> {
        if self.throws_at(place, count) {
            vec![reply, late_exception()]
        } else {
            vec![reply]
        }
    }

    fn before(&self, place: Late, count: usize, reply: Value) -> Vec<Value> {
        if self.throws_at(place, count) {
            vec![late_exception(), reply]
        } else {
            vec![reply]
        }
    }

    fn throws_at(&self, place: Late, count: usize) -> bool {
        self.late == place && count == 2
    }
}

fn is_capture(params: &Value) -> bool {
    !params["expression"]
        .as_str()
        .unwrap_or_default()
        .starts_with("new Promise")
}

fn result(method: &str, params: &Value) -> Value {
    match method {
        "Target.createBrowserContext" => json!({"browserContextId": "context-1"}),
        "Target.createTarget" => json!({"targetId": FRAME}),
        "Target.attachToTarget" => json!({"sessionId": SESSION}),
        "Page.getFrameTree" => json!({"frameTree": {"frame": {"id": FRAME}}}),
        "Page.getNavigationHistory" => json!({
            "currentIndex": 0,
            "entries": [{"id": 1, "url": ORIGIN, "title": "fixture"}],
        }),
        "Page.navigate" => json!({"frameId": FRAME}),
        "Runtime.evaluate" if is_capture(params) => {
            json!({"result": {"type": "object", "value": page_state()}})
        }
        "Runtime.evaluate" => json!({"result": {"type": "boolean", "value": true}}),
        _ => json!({}),
    }
}

fn page_state() -> Value {
    json!({
        "url": ORIGIN,
        "title": "fixture",
        "mime_type": "text/html",
        "scroll": {"x": 0, "y": 0, "max_x": 0, "max_y": 0},
        "content": {"is_html": true, "has_body": true},
        "focused": null,
        "clickables": [{"target": {"id": "arm"}, "point": {"x": 10.0, "y": 10.0}}],
    })
}

fn late_exception() -> Value {
    json!({
        "method": "Runtime.exceptionThrown",
        "sessionId": SESSION,
        "params": {
            "timestamp": 1.0,
            "exceptionDetails": {
                "exceptionId": 1,
                "text": "Uncaught",
                "lineNumber": 0,
                "columnNumber": 0,
                "url": ORIGIN,
                "exception": {"type": "object", "description": "Error: late"},
            },
        },
    })
}

fn settings() -> BrowserConfig {
    serde_json::from_value(json!({
        "origin": ORIGIN,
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

fn click_then_wait(late: Late) -> (Value, Value) {
    let browser = FakeBrowser::start(late);
    let mut driver = open_with(&settings(), &SharedBrowser(&browser.url)).expect("open the driver");
    driver.start().expect("start");
    let click = json!({"kind": "click", "target": {"id": "arm"}, "point": {"x": 10.0, "y": 10.0}});
    let clicked = driver.apply(&click).expect("click").state;
    let waited = driver
        .apply(&json!({"kind": "wait", "ms": 0}))
        .expect("wait")
        .state;
    drop(driver);
    browser.finish();
    (clicked, waited)
}

fn assert_late(clicked: &Value, waited: &Value) {
    assert_eq!(clicked["exceptions"], json!([]), "{clicked}");
    assert_eq!(
        waited["exceptions"][0]["message"], "Error: late",
        "{waited}"
    );
}

#[test]
fn an_exception_after_the_capture_reply_appears_in_the_following_state() {
    let (clicked, waited) = click_then_wait(Late::AfterTheCaptureReply);
    assert_late(&clicked, &waited);
}

#[test]
fn an_exception_during_the_screenshot_appears_in_the_following_state() {
    let (clicked, waited) = click_then_wait(Late::BeforeTheScreenshotReply);
    assert_late(&clicked, &waited);
}
