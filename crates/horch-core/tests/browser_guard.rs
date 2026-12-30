use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use horch_core::browser::endpoint::status;
use horch_core::browser::guard::{census, Census, Guard};
use horch_core::browser::{BrowserPaths, BrowserRuntime, ChromeProcess, LaunchSpec, Process};
use horch_core::procid::Stop;
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::taskledger::outbox;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::watchdog::browser_pass;
use horch_core::taskledger::Store;
use serde_json::json;

const PORT: u16 = 9444;
const WS_PATH: &str = "/devtools/browser/abc-123";
const CHROME_BIN: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const DEAD_SUPERVISOR: Process = Process {
    pid: 88,
    started: 880,
};
const NEW_SUPERVISOR: u32 = 99;

fn chrome(ppid: u32, user_data_dir: &str) -> String {
    format!("{ppid:>5} {CHROME_BIN} --headless --user-data-dir={user_data_dir} --no-first-run")
}

fn helper(user_data_dir: &str) -> String {
    format!("  401 {CHROME_BIN} Helper --type=renderer --user-data-dir={user_data_dir}")
}

fn browser_dir() -> &'static Path {
    Path::new("/Users/op/.local/state/horch/browser")
}

fn shared(instance: &str) -> String {
    browser_dir()
        .join(instance)
        .join("profile")
        .display()
        .to_string()
}

fn fleet_families() -> [(&'static str, String); 7] {
    [
        ("ui-prop-tester", "/tmp/ui-prop-tester-profile-41".into()),
        ("cap-chrome", "/tmp/cap-chrome-7Yq".into()),
        ("materials-chrome", "/tmp/materials-chrome-a1".into()),
        ("video-render-chrome", "/tmp/video-render-chrome-x".into()),
        (
            "video-qa-text-audit-chrome",
            "/tmp/video-qa-text-audit-chrome-9".into(),
        ),
        (
            "playwright-mcp",
            "/Users/op/Library/Caches/ms-playwright/mcp-chrome-1f".into(),
        ),
        (
            "chrome-devtools-mcp",
            "/Users/op/.cache/chrome-devtools-mcp/chrome-profile".into(),
        ),
    ]
}

fn families(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs.iter().map(|(k, n)| (k.to_string(), *n)).collect()
}

#[test]
fn every_fleet_profile_family_is_one_chrome_main_process() {
    let lines: Vec<String> = fleet_families()
        .iter()
        .map(|(_, dir)| chrome(300, dir))
        .collect();

    let found = census(&lines, browser_dir());

    let all: Vec<(&str, usize)> = fleet_families().iter().map(|(f, _)| (*f, 1)).collect();
    assert_eq!(found.count, 7);
    assert_eq!(found.families, families(&all));
}

#[test]
fn helpers_and_the_personal_chrome_are_not_counted() {
    let lines = vec![
        helper("/tmp/cap-chrome-7Yq"),
        helper(&shared("fleets/w1")),
        format!("  300 {CHROME_BIN}"),
        chrome(300, "/Users/op/Library/Application Support/Google/Chrome"),
        "  300 /usr/bin/node playwright-mcp --user-data-dir=/tmp/cap-chrome-1".into(),
        "  300 /usr/bin/vim notes.txt".into(),
    ];

    assert_eq!(census(&lines, browser_dir()), Census::default());
}

#[test]
fn the_shared_instances_of_every_fleet_are_not_counted() {
    let shell = "/Users/op/.local/state/horch/browser-bin/chrome-headless-shell";
    let lines = vec![
        chrome(300, &shared("fleets/w1")),
        chrome(1, &shared("fleets/w2")),
        chrome(300, &shared("local")),
        format!("  300 {shell} --headless --user-data-dir=/tmp/cap-chrome-7Yq --no-first-run"),
    ];

    let found = census(&lines, browser_dir());

    assert_eq!(found.count, 1);
    assert_eq!(found.families, families(&[("cap-chrome", 1)]));
}

#[test]
fn an_orphan_under_pid_1_counts_like_a_live_chrome() {
    let lines = vec![
        chrome(1, "/tmp/cap-chrome-old"),
        chrome(512, "/tmp/cap-chrome-new"),
        chrome(1, "/var/folders/x/T/ui-prop-tester-profile-3"),
    ];

    let found = census(&lines, browser_dir());

    assert_eq!(found.count, 3);
    assert_eq!(
        found.families,
        families(&[("cap-chrome", 2), ("ui-prop-tester", 1)])
    );
}

#[test]
fn a_profile_path_with_spaces_is_read_to_the_next_flag() {
    let dir = "/Users/op/Library/Application Support/x/cap-chrome-2";
    let found = census(&[chrome(300, dir)], browser_dir());
    assert_eq!(found.families, families(&[("cap-chrome", 1)]));
}

#[derive(Default)]
struct Fake {
    processes: Mutex<Option<Vec<String>>>,
    chrome_answers: bool,
    living: Mutex<BTreeMap<u32, u64>>,
    supervisors: Mutex<Vec<LaunchSpec>>,
    stops: Mutex<Vec<String>>,
}

impl Fake {
    fn with_chromes(n: usize) -> Fake {
        let fake = Fake::default();
        fake.set_chromes(n);
        fake
    }

    fn set_chromes(&self, n: usize) {
        let lines = (0..n)
            .map(|i| chrome(1, &format!("/tmp/cap-chrome-{i}")))
            .collect();
        *self.processes.lock().unwrap() = Some(lines);
    }

    fn spawned(&self) -> usize {
        self.supervisors.lock().unwrap().len()
    }
}

impl BrowserRuntime for Fake {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String> {
        if !self.chrome_answers || port != PORT || path != "/json/version" {
            return Err(ErrorKind::ConnectionRefused.into());
        }
        let ws = format!("ws://127.0.0.1:{PORT}{WS_PATH}");
        Ok(json!({ "webSocketDebuggerUrl": ws }).to_string())
    }

    fn spawn(&self, _spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>> {
        panic!("the watchdog never starts a Chrome");
    }

    fn spawn_supervisor(&self, spec: &LaunchSpec) -> std::io::Result<u32> {
        self.supervisors.lock().unwrap().push(spec.clone());
        self.living.lock().unwrap().insert(NEW_SUPERVISOR, 990);
        Ok(NEW_SUPERVISOR)
    }

    fn start_time(&self, pid: u32) -> Option<u64> {
        self.living.lock().unwrap().get(&pid).copied()
    }

    fn is_same(&self, pid: u32, started: u64) -> bool {
        self.start_time(pid) == Some(started)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, _time: Duration) {}

    fn signal(&self, process: Process, how: Stop) -> bool {
        self.stops
            .lock()
            .unwrap()
            .push(format!("{how:?} {}", process.pid));
        false
    }

    fn kill_group(&self, process: Process) -> bool {
        self.stops
            .lock()
            .unwrap()
            .push(format!("kill group {}", process.pid));
        false
    }

    fn processes(&self) -> std::io::Result<Vec<String>> {
        let lines = self.processes.lock().unwrap().clone();
        lines.ok_or_else(|| ErrorKind::NotFound.into())
    }
}

struct World {
    _tmp: tempfile::TempDir,
    ctx: RuntimeContext,
    paths: BrowserPaths,
    store: Store,
    run: Run,
}

impl World {
    fn new(limit: Option<&str>) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let mut env = MapEnv {
            exe: Some(tmp.path().join("horch")),
            ..MapEnv::new(tmp.path())
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
        };
        if let Some(limit) = limit {
            env = env.with("HORCH_BROWSER_GUARD_LIMIT", limit);
        }
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let mut store = Store::open(&tmp.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        World {
            paths: BrowserPaths::new(&state, None),
            _tmp: tmp,
            ctx,
            store,
            run,
        }
    }

    fn pass(&self, runtime: &Fake, guard: &mut Guard) {
        let wake = browser_pass(&self.ctx, runtime, guard);
        outbox::write_now(&self.store, &self.run.run_id, |_| Ok(wake)).unwrap();
    }

    fn notes(&self) -> Vec<String> {
        let mut stmt = self
            .store
            .conn()
            .prepare("SELECT text FROM outbox WHERE run_id = ?1 ORDER BY rowid")
            .unwrap();
        stmt.query_map([&self.run.run_id], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn live_chrome_without_supervisor(&self) {
        std::fs::create_dir_all(self.paths.profile()).unwrap();
        std::fs::write(self.paths.port_file(), format!("{PORT}\n{WS_PATH}")).unwrap();
        let state = json!({
            "pid": null,
            "started": null,
            "port": PORT,
            "ws_url": format!("ws://127.0.0.1:{PORT}{WS_PATH}"),
            "profile": self.paths.profile(),
            "launched_at": "2026-12-01T00:00:00Z",
            "idle_timeout_secs": 600,
            "supervisor": DEAD_SUPERVISOR,
        });
        std::fs::write(self.paths.state_file(), state.to_string()).unwrap();
    }
}

fn passes(w: &World, runtime: &Fake, guard: &mut Guard, chromes: &[usize]) {
    for n in chromes {
        runtime.set_chromes(*n);
        w.pass(runtime, guard);
    }
}

#[test]
fn a_count_at_the_limit_sends_no_note() {
    let w = World::new(None);
    let runtime = Fake::with_chromes(0);
    let mut guard = Guard::default();

    passes(&w, &runtime, &mut guard, &[0, 1, 3, 3, 2]);

    assert_eq!(w.notes(), Vec::<String>::new());
}

#[test]
fn a_count_over_the_limit_sends_1_note_with_the_breakdown() {
    let w = World::new(None);
    let runtime = Fake::with_chromes(0);
    let mut guard = Guard::default();

    passes(&w, &runtime, &mut guard, &[4, 5, 9, 4]);

    let notes = w.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("[horch] NOTE:"), "{notes:?}");
    assert!(
        notes[0].contains("4 fleet Chrome main processes"),
        "{notes:?}"
    );
    assert!(notes[0].contains("limit of 3"), "{notes:?}");
    assert!(notes[0].contains("cap-chrome 4"), "{notes:?}");
    assert!(notes[0].contains("horch browser status"), "{notes:?}");
    assert_eq!(*runtime.stops.lock().unwrap(), Vec::<String>::new());
}

#[test]
fn a_count_back_at_the_limit_rearms_the_guard_for_a_new_spike() {
    let w = World::new(None);
    let runtime = Fake::with_chromes(0);
    let mut guard = Guard::default();

    passes(&w, &runtime, &mut guard, &[5, 5, 3, 3, 6, 6]);

    let notes = w.notes();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes[1].contains("6 fleet Chrome main processes"),
        "{notes:?}"
    );
    assert_eq!(*runtime.stops.lock().unwrap(), Vec::<String>::new());
}

#[test]
fn the_limit_comes_from_horch_browser_guard_limit() {
    let w = World::new(Some("1"));
    let runtime = Fake::with_chromes(0);
    let mut guard = Guard::default();

    passes(&w, &runtime, &mut guard, &[1, 2]);

    let notes = w.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("limit of 1"), "{notes:?}");
}

#[test]
fn a_failed_process_list_sends_nothing_and_keeps_the_guard_state() {
    let w = World::new(None);
    let runtime = Fake::with_chromes(5);
    let mut guard = Guard::default();
    w.pass(&runtime, &mut guard);

    *runtime.processes.lock().unwrap() = None;
    w.pass(&runtime, &mut guard);
    runtime.set_chromes(5);
    w.pass(&runtime, &mut guard);

    assert_eq!(w.notes().len(), 1);
}

#[test]
fn a_pass_starts_a_supervisor_for_a_live_chrome_that_has_none() {
    let w = World::new(None);
    w.live_chrome_without_supervisor();
    let runtime = Fake {
        chrome_answers: true,
        ..Fake::with_chromes(1)
    };
    let mut guard = Guard::default();

    w.pass(&runtime, &mut guard);
    w.pass(&runtime, &mut guard);

    let spawned = runtime.supervisors.lock().unwrap();
    assert_eq!(spawned.len(), 1, "the second pass finds it alive");
    assert_eq!(spawned[0].args[..2], ["browser", "supervise"]);
    assert!(!w.paths.activity().exists(), "a pass is not browser use");
}

#[test]
fn a_pass_with_no_live_chrome_starts_no_supervisor() {
    let w = World::new(None);
    w.live_chrome_without_supervisor();
    let runtime = Fake::with_chromes(0);
    let mut guard = Guard::default();

    w.pass(&runtime, &mut guard);

    assert_eq!(runtime.spawned(), 0);
}

#[test]
fn status_reports_the_fleet_chrome_breakdown() {
    let w = World::new(None);
    let runtime = Fake::with_chromes(2);

    let report = status(&w.ctx, &runtime);

    assert_eq!(report.guard.count, Some(2));
    assert_eq!(report.guard.families, families(&[("cap-chrome", 2)]));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["guard"]["families"]["cap-chrome"], 2);
    assert_eq!(json["guard"]["limit"], 3);
}
