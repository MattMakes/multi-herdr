#![allow(dead_code)]

pub mod server;

use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use ui_prop_tester::driver::{Action, BrowserConfig, Driver, Observation};

pub use server::{Fixture, Reply};

const READY_DEADLINE: Duration = Duration::from_secs(120);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

const READY_SCRIPT: &str = "(state) => {\
    const framesLoaded = [...document.querySelectorAll('iframe')].every((frame) => {\
        const source = frame.getAttribute('src');\
        if (!source || /^(about|javascript|data):/.test(source)) return true;\
        try {\
            const inner = frame.contentDocument;\
            return !inner || (inner.readyState === 'complete' && inner.URL !== 'about:blank');\
        } catch (error) { return true; }\
    });\
    return document.readyState === 'complete' && framesLoaded;\
}";

pub fn wait_for<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + READY_DEADLINE;
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not hold within {READY_DEADLINE:?}"
        );
        std::thread::sleep(POLL_INTERVAL);
    }
}

pub fn chrome() -> Option<PathBuf> {
    if std::env::var_os("CI").is_some()
        && std::env::var("UI_PROP_TESTER_BROWSER_TESTS").as_deref() != Ok("1")
    {
        eprintln!("skipping the browser test: CI is set and UI_PROP_TESTER_BROWSER_TESTS is not 1");
        return None;
    }
    let explicit = std::env::var_os("UI_PROP_TESTER_CHROME").map(PathBuf::from);
    match ui_prop_tester::browser::find_chrome(explicit.as_deref()) {
        Some(path) => Some(path),
        None => {
            eprintln!("skipping the browser test: no Chromium found");
            None
        }
    }
}

pub fn config(origin: &str) -> BrowserConfig {
    BrowserConfig {
        origin: origin.to_string(),
        headless: true,
        no_sandbox: false,
        width: 800,
        height: 600,
        device_scale_factor: 1.0,
        grant_permissions: Vec::new(),
        virtual_time_policy: None,
        headers: Vec::new(),
        cookies: Vec::new(),
        allow_urls: Vec::new(),
        instrument_javascript: false,
        coverage_symbols: None,
        remote_debugger: None,
        create_target: false,
        chrome: None,
        own_chrome: true,
    }
}

pub struct Session {
    pub driver: Box<dyn Driver>,
    pub state: Value,
    pub screenshot: Option<Vec<u8>>,
    pub ended: bool,
    _slot: Option<OwnedSlot>,
    _tab: Option<SharedTab>,
}

const OWNED_LIMIT: usize = 2;
static OWNED_SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

pub struct OwnedSlot;

impl OwnedSlot {
    pub fn take() -> OwnedSlot {
        let (lock, released) = &OWNED_SLOTS;
        let mut taken = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while *taken >= OWNED_LIMIT {
            taken = released.wait(taken).unwrap_or_else(PoisonError::into_inner);
        }
        *taken += 1;
        OwnedSlot
    }
}

impl Drop for OwnedSlot {
    fn drop(&mut self) {
        let (lock, released) = &OWNED_SLOTS;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        released.notify_one();
    }
}

fn browser_command(websocket_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let authority = websocket_url
        .trim_start_matches("ws://")
        .split('/')
        .next()
        .unwrap_or_default();
    let stream = std::net::TcpStream::connect(authority).map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(READY_DEADLINE))
        .map_err(|error| error.to_string())?;
    let (mut socket, _) =
        tungstenite::client(websocket_url, stream).map_err(|error| error.to_string())?;
    let request = json!({"id": 1, "method": method, "params": params});
    socket
        .send(tungstenite::Message::text(request.to_string()))
        .map_err(|error| error.to_string())?;
    loop {
        let message = socket.read().map_err(|error| error.to_string())?;
        let tungstenite::Message::Text(text) = message else {
            continue;
        };
        let reply: Value =
            serde_json::from_str(text.as_str()).map_err(|error| error.to_string())?;
        if reply["id"] == 1 {
            return match reply.get("error") {
                Some(error) => Err(error.to_string()),
                None => Ok(reply["result"].clone()),
            };
        }
    }
}

struct SharedTab {
    browser: String,
    id: String,
}

impl SharedTab {
    fn open(browser: &str) -> SharedTab {
        let created = browser_command(
            browser,
            "Target.createTarget",
            json!({"url": "about:blank", "newWindow": true}),
        )
        .unwrap_or_else(|error| panic!("opening a tab in the shared browser: {error}"));
        SharedTab {
            browser: browser.to_string(),
            id: created["targetId"].as_str().unwrap_or_default().to_string(),
        }
    }

    fn page_url(&self) -> String {
        let authority = self.browser.trim_start_matches("ws://").split('/').next();
        format!(
            "ws://{}/devtools/page/{}",
            authority.unwrap_or_default(),
            self.id
        )
    }
}

impl Drop for SharedTab {
    fn drop(&mut self) {
        let _ = browser_command(
            &self.browser,
            "Target.closeTarget",
            json!({"targetId": self.id}),
        );
    }
}

static SHARED_CHROME: OnceLock<ExternalChrome> = OnceLock::new();
static SHARED_CHROME_GROUP: AtomicI32 = AtomicI32::new(0);

extern "C" fn stop_shared_chrome() {
    let group = SHARED_CHROME_GROUP.load(Ordering::SeqCst);
    if group > 0 {
        unsafe {
            libc::kill(-group, libc::SIGKILL);
        }
    }
}

pub fn shared_chrome(executable: &Path) -> &'static ExternalChrome {
    SHARED_CHROME.get_or_init(|| {
        let chrome = ExternalChrome::spawn(executable, None);
        SHARED_CHROME_GROUP.store(chrome.child.id() as i32, Ordering::SeqCst);
        unsafe {
            libc::atexit(stop_shared_chrome);
        }
        chrome
    })
}

impl Session {
    pub fn open(config: BrowserConfig) -> Option<Session> {
        Session::launch(config, None, false)
    }

    pub fn open_with(config: BrowserConfig, setup: &ui_prop_tester::SpecSetup) -> Option<Session> {
        Session::launch(config, Some(setup), false)
    }

    pub fn open_isolated(config: BrowserConfig) -> Option<Session> {
        Session::launch(config, None, true)
    }

    fn launch(
        mut config: BrowserConfig,
        setup: Option<&ui_prop_tester::SpecSetup>,
        isolated: bool,
    ) -> Option<Session> {
        let chrome = chrome()?;
        let mut slot = None;
        let mut tab = None;
        if config.remote_debugger.is_none() {
            if isolated {
                slot = Some(OwnedSlot::take());
            } else {
                let opened = SharedTab::open(&shared_chrome(&chrome).websocket_url);
                config.remote_debugger = Some(opened.page_url());
                tab = Some(opened);
            }
        }
        if config.chrome.is_none() {
            config.chrome = Some(chrome);
        }
        let mut driver = ui_prop_tester::browser::open(&config)
            .unwrap_or_else(|error| panic!("opening the browser driver: {error}"));
        if let Some(setup) = setup {
            driver.prepare(setup).expect("prepare");
        }
        let first = driver
            .start()
            .unwrap_or_else(|error| panic!("starting the browser driver: {error}"));
        let mut session = Session {
            driver,
            state: Value::Null,
            screenshot: None,
            ended: false,
            _slot: slot,
            _tab: tab,
        };
        session.record(first);
        session.await_ready();
        Some(session)
    }

    fn page_is_ready(&mut self) -> bool {
        let probe = [ui_prop_tester::RemoteExtractor {
            id: 0,
            source: READY_SCRIPT.to_string(),
        }];
        matches!(
            self.driver
                .extract(&probe)
                .map(|outcomes| outcomes.into_iter().next()),
            Ok(Some(ui_prop_tester::ExtractOutcome::Value(Value::Bool(
                true
            ))))
        )
    }

    fn await_ready(&mut self) {
        let deadline = Instant::now() + READY_DEADLINE;
        let mut waited = false;
        while !self.ended && !self.page_is_ready() {
            assert!(
                Instant::now() < deadline,
                "the page was not ready within {READY_DEADLINE:?}"
            );
            self.apply(json!({"kind": "wait", "ms": 100}));
            waited = true;
        }
        if waited && !self.ended {
            self.apply(json!({"kind": "wait", "ms": 20}));
        }
    }

    fn record(&mut self, observation: Observation) {
        self.state = observation.state;
        self.screenshot = observation.screenshot;
        self.ended = observation.ended;
    }

    pub fn apply(&mut self, action: Action) -> &Value {
        let observation = self
            .driver
            .apply(&action)
            .unwrap_or_else(|error| panic!("applying {action}: {error}"));
        self.record(observation);
        &self.state
    }

    pub fn wait_for_title(&mut self, title: &str) -> &Value {
        let deadline = Instant::now() + READY_DEADLINE;
        while self.title() != title {
            assert!(Instant::now() < deadline, "the title never was {title:?}");
            let observation = self
                .driver
                .observe_after(Duration::from_millis(50))
                .unwrap_or_else(|error| panic!("observing the page: {error}"));
            self.record(observation);
        }
        &self.state
    }

    pub fn try_apply(&mut self, action: Action) -> Result<&Value, ui_prop_tester::DriverError> {
        let observation = self.driver.apply(&action)?;
        self.record(observation);
        Ok(&self.state)
    }

    pub fn clickable(&self, predicate: impl Fn(&Value) -> bool) -> Option<Value> {
        self.state["clickables"]
            .as_array()?
            .iter()
            .find(|candidate| predicate(candidate))
            .cloned()
    }

    pub fn clickable_by_id(&self, id: &str) -> Value {
        self.clickable(|candidate| candidate["target"]["id"] == id)
            .unwrap_or_else(|| {
                panic!(
                    "no clickable with id {id} among {}",
                    self.state["clickables"]
                )
            })
    }

    pub fn has_clickable_id(&self, id: &str) -> bool {
        self.clickable(|candidate| candidate["target"]["id"] == id)
            .is_some()
    }

    pub fn click_id(&mut self, id: &str) -> &Value {
        let deadline = Instant::now() + READY_DEADLINE;
        while !self.has_clickable_id(id) && !self.ended && Instant::now() < deadline {
            self.apply(json!({"kind": "wait", "ms": 100}));
        }
        let candidate = self.clickable_by_id(id);
        self.apply(click_action(&candidate))
    }

    pub fn title(&self) -> &str {
        self.state["title"].as_str().unwrap_or_default()
    }

    pub fn url(&self) -> &str {
        self.state["url"].as_str().unwrap_or_default()
    }

    pub fn eval(&mut self, source: &str) -> Value {
        let outcomes = self
            .driver
            .extract(&[ui_prop_tester::RemoteExtractor {
                id: 0,
                source: source.to_string(),
            }])
            .expect("extract");
        match outcomes.into_iter().next() {
            Some(ui_prop_tester::ExtractOutcome::Value(value)) => value,
            other => panic!("the extractor {source} gave {other:?}"),
        }
    }

    pub fn wait_until(&mut self, source: &str) -> Value {
        for _ in 0..100 {
            let value = self.eval(source);
            if value != Value::Null && value != Value::Bool(false) {
                return value;
            }
            self.apply(json!({"kind": "wait", "ms": 100}));
        }
        panic!("{source} never held");
    }

    pub fn shutdown(mut self) {
        self.driver.shutdown().expect("shutdown");
    }
}

pub fn click_action(candidate: &Value) -> Value {
    json!({"kind": "click", "target": candidate["target"], "point": candidate["point"]})
}

pub fn page(body: &str) -> Reply {
    Reply::html(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>fixture</title></head><body>{body}</body></html>"
    ))
}

pub fn temp_html(directory: &Path, name: &str, body: &str) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(
        &path,
        format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>{name}</title></head><body>{body}</body></html>"),
    )
    .expect("write the fixture file");
    path
}

pub struct ExternalChrome {
    child: Child,
    _profile: tempfile::TempDir,
    _slot: Option<OwnedSlot>,
    pub websocket_url: String,
    pub http_url: String,
}

const WATCHDOG: &str = r#"
while kill -0 "$1" 2>/dev/null && kill -0 "$2" 2>/dev/null; do sleep 1; done
if ! kill -0 "$1" 2>/dev/null; then
    kill -KILL -- "-$2" 2>/dev/null
    sleep 1
    rm -rf "$3"
fi
"#;

fn guard_chrome(chrome: u32, profile: &Path) {
    let _ = Command::new("sh")
        .arg("-c")
        .arg(WATCHDOG)
        .arg("watchdog")
        .arg(std::process::id().to_string())
        .arg(chrome.to_string())
        .arg(profile)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
}

impl ExternalChrome {
    pub fn launch(executable: &Path) -> ExternalChrome {
        ExternalChrome::spawn(executable, Some(OwnedSlot::take()))
    }

    fn spawn(executable: &Path, slot: Option<OwnedSlot>) -> ExternalChrome {
        (0..3)
            .find_map(|_| ExternalChrome::start(executable))
            .map(|mut chrome| {
                chrome._slot = slot;
                chrome
            })
            .expect("the external browser reports its debugging address")
    }

    fn start(executable: &Path) -> Option<ExternalChrome> {
        let profile = tempfile::Builder::new()
            .prefix("ui-prop-test-external-")
            .tempdir()
            .expect("profile directory");
        let mut command = Command::new(executable);
        command
            .arg("--headless")
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg("--window-size=800,600")
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-timer-throttling",
                "--disable-backgrounding-occluded-windows",
                "--disable-renderer-backgrounding",
                "--disable-smooth-scrolling",
                "--mute-audio",
                "--use-mock-keychain",
                "--password-store=basic",
            ])
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        command.process_group(0);
        let mut child = command.spawn().expect("launch the external browser");
        guard_chrome(child.id(), profile.path());
        let stderr = child.stderr.take().expect("stderr");
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(index) = line.find("ws://") {
                    let _ = sender.send(line[index..].trim().to_string());
                }
            }
        });
        let mut chrome = ExternalChrome {
            child,
            _profile: profile,
            _slot: None,
            websocket_url: String::new(),
            http_url: String::new(),
        };
        chrome.websocket_url = receiver.recv_timeout(Duration::from_secs(30)).ok()?;
        let authority = chrome
            .websocket_url
            .trim_start_matches("ws://")
            .split('/')
            .next()
            .unwrap_or_default();
        chrome.http_url = format!("http://{authority}");
        Some(chrome)
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn wait_for_pages(&self, what: &str, holds: impl Fn(&[String]) -> bool) -> Vec<String> {
        wait_for(what, || Some(self.page_urls()).filter(|urls| holds(urls)))
    }

    pub fn page_urls(&self) -> Vec<String> {
        let authority = self.http_url.trim_start_matches("http://");
        let mut stream = std::net::TcpStream::connect(authority).expect("connect to the browser");
        use std::io::{Read, Write};
        stream
            .write_all(
                format!(
                    "GET /json/list HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .expect("request the page list");
        stream
            .set_read_timeout(Some(READY_DEADLINE))
            .expect("read timeout");
        let mut text = String::new();
        let mut chunk = [0u8; 4096];
        let body = loop {
            let read = stream.read(&mut chunk).expect("read the page list");
            text.push_str(&String::from_utf8_lossy(&chunk[..read]));
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                assert!(read > 0, "the browser closed before answering");
                continue;
            };
            let length = head.to_ascii_lowercase().lines().find_map(|line| {
                line.strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            });
            if read == 0 || length.is_some_and(|length| body.len() >= length) {
                break body.to_string();
            }
        };
        let start = body.find('[').unwrap_or(0);
        let end = body.rfind(']').map_or(body.len(), |index| index + 1);
        let list: Value = serde_json::from_str(&body[start..end]).unwrap_or(json!([]));
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["type"] == "page")
            .filter_map(|entry| entry["url"].as_str().map(str::to_string))
            .collect()
    }
}

impl Drop for ExternalChrome {
    fn drop(&mut self) {
        let group = -(self.child.id() as i32);
        #[cfg(unix)]
        unsafe {
            libc::kill(group, libc::SIGKILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(unix)]
        {
            let deadline = Instant::now() + READY_DEADLINE;
            while unsafe { libc::kill(group, 0) } == 0 && Instant::now() < deadline {
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    }
}
