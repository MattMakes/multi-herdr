use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use horch_core::browser::endpoint::{ensure, status, EndpointOptions};
use horch_core::browser::supervisor::{stop, supervise, Outcome, StopError, Stopped};
use horch_core::browser::{
    cdp, BrowserPaths, BrowserRuntime, ChromeProcess, DevTools, LaunchSpec, Process,
};
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::ids::WorkspaceId;
use horch_core::procid::Stop;
use horch_core::runtime::{MapEnv, RuntimeContext};
use serde_json::{json, Value};

const WS_PATH: &str = "/devtools/browser/abc-123";
const PORT: u16 = 9333;
const CHROME: Process = Process {
    pid: 77,
    started: 770,
};
const OLD_SUPERVISOR: Process = Process {
    pid: 88,
    started: 880,
};
const NEW_SUPERVISOR: Process = Process {
    pid: 99,
    started: 990,
};
const IDLE: Duration = Duration::from_secs(600);
const HOUR: Duration = Duration::from_secs(3600);

type Event = Box<dyn FnOnce(&Fake) + Send>;

struct Chrome {
    answers: bool,
    contexts: Value,
    list: Value,
    ignores_close: bool,
    ignores_term: bool,
    targets: Value,
    targets_fail: bool,
}

struct Fake {
    paths: BrowserPaths,
    epoch: Instant,
    elapsed: Mutex<Duration>,
    chrome: Mutex<Chrome>,
    living: Mutex<BTreeMap<u32, u64>>,
    sent: Mutex<Vec<String>>,
    supervisors: Mutex<Vec<LaunchSpec>>,
    events: Mutex<Vec<(Duration, Event)>>,
    under_lock: Mutex<Option<Event>>,
    stubborn: Mutex<Vec<u32>>,
    not_of_horch: Mutex<Vec<u32>>,
}

impl Fake {
    fn now_utc(&self) -> DateTime<Utc> {
        let base = horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap();
        base + *self.elapsed.lock().unwrap()
    }

    fn elapsed(&self) -> Duration {
        *self.elapsed.lock().unwrap()
    }

    fn at(&self, time: Duration, event: impl FnOnce(&Fake) + Send + 'static) {
        self.events.lock().unwrap().push((time, Box::new(event)));
    }

    fn once_start_lock_is_held(&self, event: impl FnOnce(&Fake) + Send + 'static) {
        *self.under_lock.lock().unwrap() = Some(Box::new(event));
    }

    fn set(&self, change: impl FnOnce(&mut Chrome)) {
        change(&mut self.chrome.lock().unwrap());
    }

    fn live(&self, process: Process) {
        self.living
            .lock()
            .unwrap()
            .insert(process.pid, process.started);
    }

    fn die(&self, pid: u32) {
        self.living.lock().unwrap().remove(&pid);
        if pid == CHROME.pid {
            self.set(|c| c.answers = false);
        }
    }

    fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }

    fn note(&self, what: String) {
        self.sent.lock().unwrap().push(what);
    }

    fn spawned(&self) -> usize {
        self.supervisors.lock().unwrap().len()
    }

    fn fire_under_lock(&self) {
        if self.paths.start_lock().exists() {
            if let Some(event) = self.under_lock.lock().unwrap().take() {
                event(self);
            }
        }
    }

    fn touch_activity(&self) {
        let stamp = horch_core::clock::stamp(self.now_utc());
        std::fs::write(self.paths.activity(), stamp).unwrap();
    }

    fn refused(&self) -> std::io::Error {
        ErrorKind::ConnectionRefused.into()
    }
}

impl BrowserRuntime for Fake {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String> {
        let chrome = self.chrome.lock().unwrap();
        match path {
            _ if !chrome.answers || port != PORT => Err(self.refused()),
            "/json/version" => Ok(json!({"webSocketDebuggerUrl": ws_url()}).to_string()),
            _ => Ok(chrome.list.to_string()),
        }
    }

    fn cdp(&self, devtools: &DevTools, method: &str) -> std::io::Result<Value> {
        assert_eq!(devtools.ws_url(), ws_url());
        self.fire_under_lock();
        if !self.chrome.lock().unwrap().answers {
            return Err(self.refused());
        }
        if method == "Browser.close" {
            self.note(method.to_string());
            if !self.chrome.lock().unwrap().ignores_close {
                self.die(CHROME.pid);
            }
            return Ok(json!({}));
        }
        let chrome = self.chrome.lock().unwrap();
        match method {
            "Target.getBrowserContexts" => Ok(chrome.contexts.clone()),
            "Target.getTargets" if chrome.targets_fail => Err(ErrorKind::TimedOut.into()),
            "Target.getTargets" => Ok(chrome.targets.clone()),
            other => panic!("unexpected CDP command {other}"),
        }
    }

    fn spawn(&self, spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>> {
        panic!("no test starts a Chrome: {spec:?}");
    }

    fn spawn_supervisor(&self, spec: &LaunchSpec) -> std::io::Result<u32> {
        self.supervisors.lock().unwrap().push(spec.clone());
        self.live(NEW_SUPERVISOR);
        Ok(NEW_SUPERVISOR.pid)
    }

    fn start_time(&self, pid: u32) -> Option<u64> {
        self.living.lock().unwrap().get(&pid).copied()
    }

    fn is_same(&self, pid: u32, started: u64) -> bool {
        self.start_time(pid) == Some(started)
    }

    fn signal(&self, process: Process, how: Stop) -> bool {
        if !self.is_same(process.pid, process.started) {
            return false;
        }
        self.note(format!("{how:?} {}", process.pid));
        let deaf_chrome = process == CHROME && self.chrome.lock().unwrap().ignores_term;
        let deaf = deaf_chrome || self.stubborn.lock().unwrap().contains(&process.pid);
        if how == Stop::Kill || !deaf {
            self.die(process.pid);
        }
        true
    }

    fn group_alive(&self, process: Process) -> bool {
        self.is_same(process.pid, process.started)
    }

    fn group_commands(&self, process: Process) -> std::io::Result<Vec<String>> {
        let profile = self.paths.profile();
        let command = if self.not_of_horch.lock().unwrap().contains(&process.pid) {
            format!("editor --user-data-dir={}-2 notes", profile.display())
        } else if process == CHROME {
            format!("chrome --user-data-dir={} --mute-audio", profile.display())
        } else {
            "horch browser supervise --idle-timeout 42".to_string()
        };
        Ok(vec![command])
    }

    fn kill_group(&self, process: Process) -> bool {
        if !self.group_alive(process) {
            return false;
        }
        self.note(format!("KillGroup {}", process.pid));
        self.die(process.pid);
        true
    }

    fn now(&self) -> Instant {
        self.epoch + self.elapsed()
    }

    fn utc_now(&self) -> DateTime<Utc> {
        self.now_utc()
    }

    fn sleep(&self, time: Duration) {
        *self.elapsed.lock().unwrap() += time;
        let now = self.elapsed();
        assert!(now < HOUR * 24, "the test runs forever");
        let due: Vec<_> = {
            let mut events = self.events.lock().unwrap();
            let (due, later) = events.drain(..).partition(|(t, _)| *t <= now);
            *events = later;
            due
        };
        for (_, event) in due {
            event(self);
        }
    }
}

struct World {
    _tmp: tempfile::TempDir,
    ctx: RuntimeContext,
    paths: BrowserPaths,
    fake: Fake,
}

impl World {
    fn empty() -> World {
        World::empty_in(None)
    }

    fn empty_in(fleet: Option<&str>) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let mut env = MapEnv {
            exe: Some(tmp.path().join("horch")),
            ..MapEnv::new(tmp.path())
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_BROWSER_CHROME", "/nowhere/chrome")
        };
        if let Some(fleet) = fleet {
            env = env.with("HORCH_WORKSPACE_ID", fleet);
        }
        let fleet = fleet.map(|f| WorkspaceId::new(f).unwrap());
        let paths = BrowserPaths::new(&state, fleet.as_ref());
        let fake = Fake {
            paths: paths.clone(),
            epoch: Instant::now(),
            elapsed: Mutex::default(),
            chrome: Mutex::new(Chrome {
                answers: false,
                contexts: json!({"browserContextIds": []}),
                list: json!([page("about:blank")]),
                ignores_close: false,
                ignores_term: false,
                targets: targets(&[target("about:blank", false)]),
                targets_fail: false,
            }),
            living: Mutex::default(),
            sent: Mutex::default(),
            supervisors: Mutex::default(),
            events: Mutex::default(),
            under_lock: Mutex::default(),
            stubborn: Mutex::default(),
            not_of_horch: Mutex::default(),
        };
        World {
            ctx: RuntimeContext::from_env(&env).unwrap(),
            _tmp: tmp,
            paths,
            fake,
        }
    }

    fn with_chrome() -> World {
        World::with_chrome_in(None)
    }

    fn with_chrome_in(fleet: Option<&str>) -> World {
        let w = World::empty_in(fleet);
        std::fs::create_dir_all(w.paths.profile()).unwrap();
        std::fs::write(w.paths.port_file(), format!("{PORT}\n{WS_PATH}")).unwrap();
        w.write_state(Some(CHROME), None);
        w.fake.live(CHROME);
        w.fake.set(|c| c.answers = true);
        w
    }

    fn write_state(&self, chrome: Option<Process>, supervisor: Option<Process>) {
        let state = json!({
            "pid": chrome.map(|c| c.pid),
            "started": chrome.map(|c| c.started),
            "port": PORT,
            "ws_url": ws_url(),
            "profile": self.paths.profile(),
            "launched_at": "2026-12-01T09:00:00Z",
            "idle_timeout_secs": 42,
            "supervisor": supervisor,
        });
        std::fs::write(self.paths.state_file(), state.to_string()).unwrap();
    }

    fn state(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.paths.state_file()).unwrap()).unwrap()
    }

    fn hold_supervisor_lock(&self, holder: Process, exe: Option<&std::path::Path>) {
        let lock = self.paths.supervisor_lock();
        write_lock(&lock, holder);
        let exe = exe.and_then(horch_core::exeid::exe_identity);
        if let Some(exe) = exe {
            std::fs::write(lock.join("exe"), serde_json::to_vec(&exe).unwrap()).unwrap();
        }
    }

    fn unchanged_exe(&self) -> std::path::PathBuf {
        let path = self._tmp.path().join("running-horch");
        std::fs::write(&path, b"v1").unwrap();
        path
    }

    fn supervised_by(&self, holder: Process) {
        self.fake.live(holder);
        self.hold_supervisor_lock(holder, Some(&self.unchanged_exe()));
    }

    fn supervise_until(&self, end: Duration) -> Outcome {
        let stopped = || self.fake.elapsed() >= end;
        supervise(&self.ctx, &self.fake, Some(IDLE), &stopped).unwrap()
    }

    fn stop(&self, force: bool) -> anyhow::Result<Stopped> {
        stop(&self.ctx, &self.fake, force)
    }

    fn endpoint(&self) -> String {
        ensure(&self.ctx, &self.fake, &EndpointOptions::default())
            .unwrap()
            .ws_url
    }

    fn assert_cleared(&self) {
        assert!(!self.paths.port_file().exists(), "DevToolsActivePort");
        assert!(!self.paths.state_file().exists(), "state.json");
        assert!(!self.paths.start_lock().exists(), "start.lock");
    }

    fn assert_kept(&self) {
        assert!(self.paths.port_file().exists(), "DevToolsActivePort");
        assert!(self.paths.state_file().exists(), "state.json");
        assert!(!self.paths.start_lock().exists(), "start.lock");
    }
}

fn ws_url() -> String {
    format!("ws://127.0.0.1:{PORT}{WS_PATH}")
}

fn page(url: &str) -> Value {
    json!({"type": "page", "url": url, "webSocketDebuggerUrl": "ws://127.0.0.1/devtools/page/1"})
}

fn target(url: &str, attached: bool) -> Value {
    json!({"targetId": "T", "type": "page", "url": url, "attached": attached})
}

fn targets(infos: &[Value]) -> Value {
    json!({ "targetInfos": infos })
}

fn write_lock(lock: &std::path::Path, holder: Process) {
    let owner = json!({
        "pid": holder.pid,
        "host": "test",
        "acquired_at": "2026-12-01T09:00:00Z",
        "nonce": "n",
        "started": holder.started,
        "stale_after_s": 100_000_000_u64,
    });
    std::fs::create_dir_all(lock).unwrap();
    std::fs::write(lock.join("owner"), owner.to_string()).unwrap();
}

fn this_process() -> Process {
    let pid = std::process::id();
    Process {
        pid,
        started: horch_core::procid::start_time(pid).unwrap(),
    }
}

#[test]
fn an_idle_chrome_is_closed_after_the_timeout() {
    let w = World::with_chrome();

    let outcome = w.supervise_until(HOUR);

    assert_eq!(outcome, Outcome::IdleStopped);
    assert_eq!(w.fake.sent(), ["Browser.close"]);
    let waited = w.fake.elapsed();
    assert!(
        waited >= IDLE && waited < IDLE + Duration::from_secs(16),
        "{waited:?}"
    );
    w.assert_cleared();
    assert!(!w.paths.supervisor_lock().exists());
}

#[test]
fn a_client_without_a_target_that_comes_back_in_time_keeps_its_browser() {
    let w = World::with_chrome();
    for (secs, attached) in [(100, true), (200, false), (780, true), (790, false)] {
        w.fake.at(Duration::from_secs(secs), move |f| {
            f.set(|c| c.targets = targets(&[target("http://localhost/", attached)]));
        });
    }

    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    let waited = w.fake.elapsed();
    assert!(
        waited >= Duration::from_secs(1390) && waited < Duration::from_secs(1421),
        "{waited:?}"
    );
}

#[test]
fn what_a_dead_client_left_does_not_keep_chrome_running() {
    let w = World::with_chrome();
    w.fake.set(|c| {
        c.contexts = json!({"browserContextIds": ["A", "B"]});
        c.list = json!([page("about:blank"), page("http://localhost/")]);
        c.targets = targets(&[
            target("about:blank", false),
            target("http://localhost/", false),
        ]);
    });
    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    assert!(w.fake.elapsed() < IDLE + Duration::from_secs(16));
}

#[test]
fn a_target_with_a_client_keeps_chrome_running() {
    let unknown = json!({"type": "page", "url": "about:blank"});
    for reply in [
        targets(&[target("about:blank", true)]),
        targets(&[target("about:blank", false), target("http://x/", true)]),
        targets(&[unknown]),
        json!({"not": "a list"}),
    ] {
        let w = World::with_chrome();
        w.fake.set(|c| c.targets = reply.clone());
        assert_eq!(w.supervise_until(HOUR), Outcome::Terminated, "{reply}");
        assert!(w.fake.sent().is_empty(), "{reply}");
        w.assert_kept();
    }
}

#[test]
fn a_chrome_whose_targets_are_unknown_is_not_stopped() {
    let w = World::with_chrome();
    w.fake.set(|c| c.targets_fail = true);
    assert_eq!(w.supervise_until(HOUR), Outcome::Terminated);
    assert!(w.fake.sent().is_empty());
}

#[test]
fn recent_activity_holds_the_idle_timer_for_60_seconds() {
    let w = World::with_chrome();
    w.fake.touch_activity();
    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    let waited = w.fake.elapsed();
    assert!(
        waited >= IDLE + Duration::from_secs(60) && waited < IDLE + Duration::from_secs(91),
        "{waited:?}"
    );
}

#[test]
fn a_client_that_arrives_mid_countdown_restarts_the_countdown() {
    let w = World::with_chrome();
    w.fake.at(Duration::from_secs(590), Fake::touch_activity);
    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    assert!(w.fake.elapsed() >= Duration::from_secs(590 + 60 + 600));
}

#[test]
fn a_client_that_arrives_before_the_recheck_aborts_the_stop() {
    let arrivals: [fn(&Fake); 2] = [
        |f| f.set(|c| c.targets = targets(&[target("about:blank", true)])),
        Fake::touch_activity,
    ];
    for arrive in arrivals {
        let w = World::with_chrome();
        w.fake.once_start_lock_is_held(arrive);
        assert_eq!(
            w.supervise_until(Duration::from_secs(620)),
            Outcome::Terminated
        );
        assert!(w.fake.sent().is_empty());
        w.assert_kept();
    }
}

#[test]
fn a_sigterm_under_the_start_lock_stops_nothing() {
    let w = World::with_chrome();
    let asked = std::sync::atomic::AtomicBool::new(false);
    let locked = || {
        let held = w.paths.start_lock().exists();
        asked.fetch_or(held, std::sync::atomic::Ordering::SeqCst);
        held
    };
    let outcome = supervise(&w.ctx, &w.fake, Some(IDLE), &locked).unwrap();
    assert_eq!(outcome, Outcome::Terminated);
    assert!(asked.into_inner() && w.fake.sent().is_empty());
    w.assert_kept();
}

#[test]
fn a_busy_start_lock_postpones_the_stop() {
    let w = World::with_chrome();
    write_lock(&w.paths.start_lock(), this_process());
    w.fake.at(Duration::from_secs(900), |f| {
        std::fs::remove_dir_all(f.paths.start_lock()).unwrap();
    });
    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    assert!(w.fake.elapsed() >= Duration::from_secs(900));
}

#[test]
fn a_sigterm_ends_the_supervisor_between_polls_and_leaves_chrome() {
    let w = World::with_chrome();
    assert_eq!(
        w.supervise_until(Duration::from_secs(31)),
        Outcome::Terminated
    );
    let waited = w.fake.elapsed();
    assert!(
        waited < Duration::from_secs(32),
        "not a whole poll: {waited:?}"
    );
    assert!(w.fake.sent().is_empty());
    assert!(!w.paths.supervisor_lock().exists());
    w.assert_kept();
}

#[test]
fn a_chrome_that_died_is_cleaned_up() {
    let w = World::with_chrome();
    w.fake.at(Duration::from_secs(100), |f| f.die(CHROME.pid));
    assert_eq!(w.supervise_until(HOUR), Outcome::ChromeGone);
    assert!(w.fake.elapsed() < Duration::from_secs(120));
    w.assert_cleared();
}

#[test]
fn a_chrome_that_answers_again_under_the_lock_is_kept() {
    let w = World::with_chrome();
    w.fake.set(|c| c.answers = false);
    w.fake.living.lock().unwrap().clear();
    let paths = w.paths.clone();
    let stopped = || {
        if paths.start_lock().exists() {
            w.fake.set(|c| c.answers = true);
        }
        w.fake.elapsed() >= Duration::from_secs(60)
    };
    let outcome = supervise(&w.ctx, &w.fake, Some(IDLE), &stopped).unwrap();
    assert_eq!(outcome, Outcome::Terminated);
    w.assert_kept();
}

#[test]
fn a_chrome_that_runs_but_does_not_answer_keeps_its_files() {
    let w = World::with_chrome();
    w.fake.set(|c| c.answers = false);
    assert_eq!(w.supervise_until(HOUR), Outcome::Terminated);
    w.assert_kept();
}

#[test]
fn an_idle_chrome_that_ignores_close_is_killed_after_5_seconds() {
    let w = World::with_chrome();
    w.fake.set(|c| c.ignores_close = true);
    assert_eq!(w.supervise_until(HOUR), Outcome::IdleStopped);
    assert_eq!(w.fake.sent(), ["Browser.close", "KillGroup 77"]);
    assert!(w.fake.elapsed() >= IDLE + Duration::from_secs(5));
    w.assert_cleared();
}

#[test]
fn a_second_supervisor_leaves_at_once() {
    let w = World::with_chrome();
    write_lock(&w.paths.supervisor_lock(), this_process());
    assert_eq!(w.supervise_until(HOUR), Outcome::AlreadyRuns);
    assert_eq!(w.fake.elapsed(), Duration::ZERO);
    assert!(w.paths.supervisor_lock().exists());
}

#[test]
fn the_lock_names_the_binary_of_its_supervisor() {
    let w = World::with_chrome();
    let exe = w._tmp.path().join("horch");
    std::fs::write(&exe, b"v1").unwrap();
    let seen = Mutex::new(Value::Null);
    let stopped = || {
        let raw = std::fs::read(w.paths.supervisor_lock().join("exe")).unwrap();
        *seen.lock().unwrap() = serde_json::from_slice(&raw).unwrap();
        true
    };
    supervise(&w.ctx, &w.fake, None, &stopped).unwrap();
    let want = horch_core::exeid::exe_identity(&exe).unwrap();
    assert_eq!(seen.into_inner().unwrap()["path"], want.path);
}

#[test]
fn endpoint_starts_a_missing_supervisor_and_records_it() {
    let w = World::with_chrome();

    assert_eq!(w.endpoint(), ws_url());

    let specs = w.fake.supervisors.lock().unwrap();
    assert_eq!(specs.len(), 1);
    assert!(specs[0].bin.ends_with("horch"));
    assert_eq!(
        specs[0].args,
        ["browser", "supervise", "--idle-timeout", "42"]
    );
    assert_eq!(specs[0].log, w.paths.supervisor_log());
    let state = w.state();
    assert_eq!(state["supervisor"], json!({"pid": 99, "started": 990}));
    assert_eq!(state["pid"], 77, "the Chrome record stays");
    assert!(!w.paths.start_lock().exists());
}

#[test]
fn the_supervisor_of_a_fleet_is_told_its_fleet() {
    let w = World::with_chrome_in(Some("w1"));

    w.endpoint();

    let specs = w.fake.supervisors.lock().unwrap();
    assert_eq!(
        specs[0].args,
        [
            "browser",
            "supervise",
            "--idle-timeout",
            "42",
            "--workspace",
            "w1"
        ]
    );
    assert!(w.paths.root().ends_with("browser/fleets/w1"));
    assert_eq!(specs[0].log, w.paths.supervisor_log());
}

#[test]
fn endpoint_keeps_a_live_supervisor() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);
    w.endpoint();
    assert_eq!(w.fake.spawned(), 0);
    assert!(w.fake.sent().is_empty());
}

#[test]
fn endpoint_waits_for_a_supervisor_that_has_not_taken_its_lock_yet() {
    let w = World::with_chrome();
    w.endpoint();
    w.endpoint();
    assert_eq!(w.fake.spawned(), 1);
}

#[test]
fn endpoint_replaces_a_dead_supervisor() {
    let w = World::with_chrome();
    w.hold_supervisor_lock(OLD_SUPERVISOR, Some(&w.unchanged_exe()));
    w.write_state(Some(CHROME), Some(OLD_SUPERVISOR));
    w.endpoint();
    assert_eq!(w.fake.spawned(), 1);
    assert!(w.fake.sent().is_empty(), "a dead process gets no signal");
}

#[test]
fn endpoint_does_not_take_a_recycled_pid_for_a_supervisor() {
    let w = World::with_chrome();
    w.hold_supervisor_lock(OLD_SUPERVISOR, Some(&w.unchanged_exe()));
    w.fake.live(Process {
        started: 1,
        ..OLD_SUPERVISOR
    });
    w.endpoint();
    assert_eq!(w.fake.spawned(), 1);
    assert!(w.fake.sent().is_empty());
}

#[test]
fn endpoint_replaces_a_changed_supervisor_with_the_horch_that_runs() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);
    let recorded = w._tmp.path().join("running-horch");
    std::fs::write(&recorded, b"v2 is longer").unwrap();

    w.endpoint();

    assert_eq!(w.fake.sent(), ["Term 88"]);
    let specs = w.fake.supervisors.lock().unwrap();
    assert_eq!(specs[0].bin, w._tmp.path().join("horch"));
}

#[test]
fn endpoint_leaves_the_supervisor_to_the_holder_of_the_start_lock() {
    let w = World::with_chrome();
    write_lock(&w.paths.start_lock(), this_process());
    assert_eq!(w.endpoint(), ws_url());
    assert_eq!(w.fake.spawned(), 0);
}

#[test]
fn endpoint_waits_for_a_supervisor_that_is_stopping_chrome() {
    let w = World::with_chrome();
    let me = this_process();
    w.supervised_by(me);
    write_lock(&w.paths.start_lock(), me);
    let called = std::sync::atomic::AtomicBool::new(false);

    std::thread::scope(|s| {
        let call = s.spawn(|| {
            let url = w.endpoint();
            called.store(true, std::sync::atomic::Ordering::SeqCst);
            url
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        while !w.paths.activity().exists() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !called.load(std::sync::atomic::Ordering::SeqCst),
            "it returned a Chrome that closes"
        );
        std::fs::remove_dir_all(w.paths.start_lock()).unwrap();
        assert_eq!(call.join().unwrap(), ws_url());
    });
}

#[test]
fn stop_closes_chrome_and_its_supervisor() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);

    assert_eq!(w.stop(false).unwrap(), Stopped::Stopped);

    assert_eq!(w.fake.sent(), ["Term 88", "Browser.close"]);
    assert_eq!(w.fake.elapsed(), Duration::ZERO, "nothing to wait for");
    w.assert_cleared();
}

#[test]
fn stop_reaches_a_supervisor_that_has_not_taken_its_lock_yet() {
    let w = World::with_chrome();
    w.write_state(Some(CHROME), Some(NEW_SUPERVISOR));
    w.fake.live(NEW_SUPERVISOR);
    w.stop(false).unwrap();
    assert_eq!(w.fake.sent(), ["Term 99", "Browser.close"]);
}

#[test]
fn stop_kills_a_chrome_that_ignores_close() {
    let w = World::with_chrome();
    w.fake.set(|c| c.ignores_close = true);
    w.stop(false).unwrap();
    assert_eq!(w.fake.sent(), ["Browser.close", "KillGroup 77"]);
    let waited = w.fake.elapsed();
    assert!(
        waited >= Duration::from_secs(5) && waited < Duration::from_secs(6),
        "{waited:?}"
    );
    w.assert_cleared();
}

#[test]
fn a_forced_stop_terminates_without_a_close() {
    let w = World::with_chrome();
    w.stop(true).unwrap();
    assert_eq!(w.fake.sent(), ["Term 77"]);
    w.assert_cleared();
}

#[test]
fn a_forced_stop_kills_a_chrome_that_ignores_sigterm() {
    let w = World::with_chrome();
    w.fake.set(|c| c.ignores_term = true);
    w.stop(true).unwrap();
    assert_eq!(w.fake.sent(), ["Term 77", "KillGroup 77"]);
    w.assert_cleared();
}

#[test]
fn stop_kills_a_chrome_that_does_not_answer() {
    let w = World::with_chrome();
    w.fake.set(|c| {
        c.answers = false;
        c.ignores_term = true;
    });
    w.stop(false).unwrap();
    assert_eq!(w.fake.sent(), ["Term 77", "KillGroup 77"]);
    w.assert_cleared();
}

#[test]
fn stop_never_signals_a_recycled_pid() {
    for force in [false, true] {
        let w = World::with_chrome();
        w.hold_supervisor_lock(OLD_SUPERVISOR, None);
        w.fake.die(CHROME.pid);
        for process in [CHROME, OLD_SUPERVISOR] {
            w.fake.live(Process {
                started: 1,
                ..process
            });
        }
        assert_eq!(w.stop(force).unwrap(), Stopped::WasStopped);
        assert!(w.fake.sent().is_empty(), "{:?}", w.fake.sent());
        assert_eq!(w.fake.start_time(CHROME.pid), Some(1));
        w.assert_cleared();
    }
}

#[test]
fn stop_signals_no_recorded_process_that_is_not_of_this_browser() {
    for force in [false, true] {
        let w = World::with_chrome();
        w.supervised_by(OLD_SUPERVISOR);
        w.fake.set(|c| c.answers = false);
        let others = [CHROME.pid, OLD_SUPERVISOR.pid];
        w.fake.not_of_horch.lock().unwrap().extend(others);

        assert_eq!(w.stop(force).unwrap(), Stopped::WasStopped);

        assert!(w.fake.sent().is_empty(), "{:?}", w.fake.sent());
        for pid in others {
            assert!(w.fake.start_time(pid).is_some(), "{pid}");
        }
    }
}

#[test]
fn a_chrome_that_answers_is_closed_when_its_recorded_process_is_another() {
    let w = World::with_chrome();
    w.fake.not_of_horch.lock().unwrap().push(CHROME.pid);
    assert_eq!(w.stop(true).unwrap(), Stopped::Stopped);
    assert_eq!(w.fake.sent(), ["Browser.close"]);
}

#[test]
fn endpoint_signals_no_holder_of_the_lock_that_is_not_a_supervisor() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);
    std::fs::write(w._tmp.path().join("running-horch"), b"v2 is longer").unwrap();
    w.fake.not_of_horch.lock().unwrap().push(OLD_SUPERVISOR.pid);

    assert_eq!(w.endpoint(), ws_url());

    assert!(w.fake.sent().is_empty(), "{:?}", w.fake.sent());
    assert_eq!(w.fake.spawned(), 0);
}

#[test]
fn stop_kills_a_supervisor_that_ignores_sigterm() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);
    w.fake.stubborn.lock().unwrap().push(88);
    w.stop(false).unwrap();
    assert_eq!(w.fake.sent(), ["Term 88", "Browser.close", "Kill 88"]);
}

#[test]
fn stop_of_a_stopped_chrome_succeeds_and_creates_nothing() {
    let w = World::empty();
    assert_eq!(w.stop(false).unwrap(), Stopped::WasStopped);
    assert_eq!(w.stop(true).unwrap(), Stopped::WasStopped);
    assert!(!w.paths.root().exists());
}

#[test]
fn stop_clears_the_files_of_a_dead_chrome() {
    let w = World::with_chrome();
    w.fake.die(CHROME.pid);
    assert_eq!(w.stop(false).unwrap(), Stopped::WasStopped);
    assert_eq!(w.stop(false).unwrap(), Stopped::WasStopped);
    w.assert_cleared();
}

#[test]
fn stop_closes_a_chrome_of_unknown_pid() {
    for force in [false, true] {
        let w = World::with_chrome();
        w.write_state(None, None);
        assert_eq!(w.stop(force).unwrap(), Stopped::Stopped);
        assert_eq!(w.fake.sent(), ["Browser.close"]);
        w.assert_cleared();
    }
}

#[test]
fn stop_fails_and_keeps_the_files_of_a_chrome_it_cannot_end() {
    let w = World::with_chrome();
    w.write_state(None, None);
    w.fake.set(|c| c.ignores_close = true);
    let error = w.stop(false).unwrap_err();
    assert_eq!(
        error.downcast_ref::<StopError>(),
        Some(&StopError::StillRuns { pid: None }),
        "{error:#}"
    );
    w.assert_kept();
}

fn damage_state(w: &World) {
    std::fs::write(w.paths.state_file(), "{\"pid\": 7").unwrap();
}

#[cfg(unix)]
fn forbid_state(w: &World) {
    use std::os::unix::fs::PermissionsExt;
    let closed = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(w.paths.state_file(), closed).unwrap();
}

#[cfg(not(unix))]
fn forbid_state(w: &World) {
    damage_state(w);
}

const UNREADABLE: [fn(&World); 2] = [damage_state, forbid_state];

fn assert_names_the_way_out(w: &World, error: &anyhow::Error) {
    let said = format!("{error:#}");
    for path in [w.paths.profile(), w.paths.state_file()] {
        assert!(said.contains(&path.display().to_string()), "{said}");
    }
}

#[test]
fn a_supervisor_that_cannot_read_the_state_of_a_silent_chrome_keeps_its_files() {
    for make_unreadable in UNREADABLE {
        let w = World::with_chrome();
        w.fake.set(|c| c.answers = false);
        make_unreadable(&w);

        assert_eq!(w.supervise_until(HOUR), Outcome::Terminated);

        assert!(w.fake.sent().is_empty(), "{:?}", w.fake.sent());
        w.assert_kept();
    }
}

#[test]
fn a_supervisor_leaves_when_the_operator_removes_the_damaged_state() {
    let w = World::with_chrome();
    w.fake.die(CHROME.pid);
    damage_state(&w);
    w.fake.at(IDLE, |fake| {
        std::fs::remove_file(fake.paths.state_file()).unwrap();
    });

    assert_eq!(w.supervise_until(HOUR), Outcome::ChromeGone);
    w.assert_cleared();
}

#[test]
fn stop_refuses_when_it_cannot_read_the_state_of_a_silent_chrome() {
    for make_unreadable in UNREADABLE {
        let w = World::with_chrome();
        w.supervised_by(OLD_SUPERVISOR);
        w.fake.set(|c| c.answers = false);
        make_unreadable(&w);

        let error = w.stop(true).unwrap_err();

        assert_names_the_way_out(&w, &error);
        assert!(w.fake.sent().is_empty(), "{:?}", w.fake.sent());
        w.assert_kept();
    }
}

#[test]
fn stop_closes_a_chrome_that_answers_when_its_state_is_damaged() {
    let w = World::with_chrome();
    damage_state(&w);
    assert_eq!(w.stop(false).unwrap(), Stopped::Stopped);
    assert_eq!(w.fake.sent(), ["Browser.close"]);
    w.assert_cleared();
}

#[test]
fn endpoint_starts_no_second_chrome_over_a_state_it_cannot_read() {
    for make_unreadable in UNREADABLE {
        let w = World::with_chrome();
        w.fake.set(|c| c.answers = false);
        make_unreadable(&w);

        let error = ensure(&w.ctx, &w.fake, &EndpointOptions::default()).unwrap_err();

        assert_names_the_way_out(&w, &error);
        w.assert_kept();
    }
}

#[test]
fn endpoint_attaches_to_a_live_chrome_and_keeps_a_damaged_state() {
    let w = World::with_chrome();
    damage_state(&w);
    let before = std::fs::read(w.paths.state_file()).unwrap();

    assert_eq!(w.endpoint(), ws_url());

    assert_eq!(std::fs::read(w.paths.state_file()).unwrap(), before);
    assert_eq!(w.fake.spawned(), 0);
}

#[test]
fn status_shows_the_supervisor_the_contexts_and_the_idle_time() {
    let w = World::with_chrome();
    let me = this_process();
    w.fake.live(me);
    w.fake
        .set(|c| c.contexts = json!({"browserContextIds": []}));
    let seen = Mutex::new(None);
    let stopped = || {
        if w.fake.elapsed() < Duration::from_secs(100) {
            return false;
        }
        *seen.lock().unwrap() = Some(status(&w.ctx, &w.fake));
        true
    };

    supervise(&w.ctx, &w.fake, Some(IDLE), &stopped).unwrap();

    let report = seen.into_inner().unwrap().unwrap();
    let supervisor = report.supervisor.unwrap();
    assert_eq!((supervisor.pid, supervisor.alive), (me.pid, true));
    assert_eq!(report.contexts, Some(0));
    assert_eq!(report.idle_secs, Some(100));
    assert_eq!(report.idle_timeout_secs, 42);
}

#[test]
fn status_counts_contexts_and_shows_no_idle_time_while_one_is_open() {
    let w = World::with_chrome();
    w.supervised_by(OLD_SUPERVISOR);
    w.fake
        .set(|c| c.contexts = json!({"browserContextIds": ["A", "B"]}));
    let report = status(&w.ctx, &w.fake);
    assert_eq!((report.contexts, report.idle_secs), (Some(2), None));
}

#[test]
fn status_does_not_count_the_default_context() {
    let w = World::with_chrome();
    w.fake.set(|c| {
        c.contexts = json!({"browserContextIds": ["D"], "defaultBrowserContextId": "D"});
    });
    assert_eq!(status(&w.ctx, &w.fake).contexts, Some(0));
}

#[test]
fn status_shows_a_dead_supervisor_and_starts_none() {
    let w = World::with_chrome();
    w.write_state(Some(CHROME), Some(OLD_SUPERVISOR));
    let report = status(&w.ctx, &w.fake);
    let supervisor = report.supervisor.unwrap();
    assert_eq!((supervisor.pid, supervisor.alive), (88, false));
    assert_eq!(w.fake.spawned(), 0);
}

const ACCEPTED: &str = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
    Connection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
const LONG: Duration = Duration::from_secs(60);

struct MockSocket {
    devtools: DevTools,
    thread: JoinHandle<(String, Value)>,
}

impl MockSocket {
    fn start(head: &'static str, frames: Vec<u8>) -> MockSocket {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(LONG)).unwrap();
            let request = read_head(&mut stream);
            stream.write_all(head.as_bytes()).unwrap();
            if !head.starts_with("HTTP/1.1 101") {
                return (request, Value::Null);
            }
            let Some(message) = read_masked(&mut stream) else {
                return (request, Value::Null);
            };
            stream.write_all(&frames).unwrap();
            let _ = stream.read(&mut [0]);
            (request, message)
        });
        MockSocket {
            devtools: DevTools::parse(&format!("{port}\n{WS_PATH}")).unwrap(),
            thread,
        }
    }

    fn call(&self, method: &str) -> std::io::Result<Value> {
        cdp::call(&self.devtools, method, LONG)
    }

    fn seen(self) -> (String, Value) {
        self.thread.join().unwrap()
    }
}

fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

fn read_masked(stream: &mut TcpStream) -> Option<Value> {
    let mut head = [0; 2];
    stream.read_exact(&mut head).ok()?;
    assert_eq!(head[0], 0x81, "one final text frame");
    assert_eq!(head[1] & 0x80, 0x80, "a client frame is masked");
    let mut mask = [0; 4];
    stream.read_exact(&mut mask).unwrap();
    let mut body = vec![0; usize::from(head[1] & 0x7f)];
    stream.read_exact(&mut body).unwrap();
    for (i, byte) in body.iter_mut().enumerate() {
        *byte ^= mask[i % 4];
    }
    Some(serde_json::from_slice(&body).unwrap())
}

fn frame(first: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![first];
    match body.len() {
        len @ 0..=125 => out.push(len as u8),
        len @ 126..=65535 => {
            out.push(126);
            out.extend((len as u16).to_be_bytes());
        }
        len => {
            out.push(127);
            out.extend((len as u64).to_be_bytes());
        }
    }
    out.extend(body);
    out
}

fn text(value: Value) -> Vec<u8> {
    frame(0x81, value.to_string().as_bytes())
}

#[test]
fn cdp_reads_the_open_contexts() {
    let reply = json!({"id": 1, "result": {"browserContextIds": ["A"]}});
    let server = MockSocket::start(ACCEPTED, text(reply));

    let result = server.call("Target.getBrowserContexts").unwrap();

    assert_eq!(result, json!({"browserContextIds": ["A"]}));
    let port = server.devtools.port;
    let (request, message) = server.seen();
    assert!(request.starts_with(&format!("GET {WS_PATH} HTTP/1.1\r\n")));
    for header in [
        &format!("Host: 127.0.0.1:{port}") as &str,
        "Upgrade: websocket",
        "Connection: Upgrade",
        "Sec-WebSocket-Version: 13",
    ] {
        assert!(request.contains(&format!("{header}\r\n")), "{request}");
    }
    assert!(
        !request.contains("Origin:"),
        "Chrome refuses an unknown origin"
    );
    assert_eq!(
        message,
        json!({"id": 1, "method": "Target.getBrowserContexts"})
    );
}

#[test]
fn cdp_closes_the_browser() {
    let server = MockSocket::start(ACCEPTED, text(json!({"id": 1, "result": {}})));
    assert_eq!(server.call("Browser.close").unwrap(), json!({}));
    assert_eq!(server.seen().1["method"], "Browser.close");
}

#[test]
fn cdp_skips_events_and_pings_and_joins_fragments() {
    let reply = json!({"id": 1, "result": {"ok": "x".repeat(70_000)}}).to_string();
    let (first, rest) = reply.as_bytes().split_at(300);
    let frames = [
        text(json!({"method": "Target.targetCreated", "params": {}})),
        text(json!({"id": 9, "result": {}})),
        frame(0x01, first),
        frame(0x89, b"ping"),
        frame(0x80, rest),
    ]
    .concat();
    let server = MockSocket::start(ACCEPTED, frames);
    let result = server.call("Target.getBrowserContexts").unwrap();
    assert_eq!(result["ok"].as_str().map(str::len), Some(70_000));
    server.seen();
}

#[test]
fn cdp_refuses_a_handshake_it_cannot_trust() {
    for head in [
        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 101 Switching Protocols\r\nSec-WebSocket-Accept: wrong\r\n\r\n",
        "HTTP/1.1 101 Switching Protocols\r\n\r\n",
        "SSH-2.0\r\n\r\n",
    ] {
        let server = MockSocket::start(head, Vec::new());
        let error = server.call("Browser.close").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData, "{head:?}");
        server.seen();
    }
}

#[test]
fn cdp_refuses_a_frame_it_cannot_trust() {
    let huge = [&[0x81, 127][..], &u64::MAX.to_be_bytes()].concat();
    for (frames, kind) in [
        (huge, ErrorKind::InvalidData),
        (vec![0x81, 0x82, 1, 2, 3, 4, 0, 0], ErrorKind::InvalidData),
        (frame(0x82, b"binary"), ErrorKind::InvalidData),
        (frame(0x81, b"not json"), ErrorKind::InvalidData),
        (frame(0x80, b"{}"), ErrorKind::InvalidData),
        (
            text(json!({"id": 1, "error": {"message": "no"}})),
            ErrorKind::InvalidData,
        ),
        (frame(0x88, &[]), ErrorKind::ConnectionAborted),
    ] {
        let server = MockSocket::start(ACCEPTED, frames.clone());
        let error = server.call("Browser.close").unwrap_err();
        assert_eq!(error.kind(), kind, "{frames:?}");
        server.seen();
    }
}

#[test]
fn cdp_gives_up_on_a_silent_server() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let devtools = DevTools::parse(&format!("{port}\n{WS_PATH}")).unwrap();
    let error = cdp::call(&devtools, "Browser.close", Duration::from_millis(50)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
}

#[test]
fn cdp_reports_a_socket_that_ends() {
    let server = MockSocket::start(ACCEPTED, vec![0x81, 20, b'{']);
    let devtools = server.devtools.clone();
    let error = cdp::call(&devtools, "Browser.close", Duration::from_millis(200)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    server.seen();
}
