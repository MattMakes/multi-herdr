use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use horch_core::clock;
use horch_core::routing::quota_override::{
    OverrideChange, OverrideRequest, StateOverride, StateRequest, WindowRequest,
};
use horch_core::routing::snapshot::{self, CommittedOverride};
use serde::Deserialize;
use serde_json::json;

use super::{Ctx, Reply};
use crate::cmd::quotacmd;

const REFRESH_WAIT: Duration = Duration::from_secs(15);
const FRAME_WAIT: Duration = Duration::from_secs(2);

fn until_probe() -> String {
    "until_probe".into()
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Body {
    MarkExhausted {
        pool: String,
        prior: Option<StateOverride>,
    },
    UndoState {
        pool: String,
        expected: StateOverride,
        prior: Option<StateOverride>,
    },
    Set {
        pool: String,
        windows: Vec<WindowRequest>,
        #[serde(default = "until_probe")]
        hold: String,
        #[serde(default)]
        note: Option<String>,
    },
    ForceState {
        pool: String,
        state: String,
        #[serde(default)]
        resets_at: Option<String>,
        #[serde(default = "until_probe")]
        hold: String,
        #[serde(default)]
        note: Option<String>,
    },
    Clear {
        pool: String,
        #[serde(default)]
        window: Option<String>,
        #[serde(default)]
        scope_model: Option<String>,
        #[serde(default)]
        state: bool,
    },
}

impl Body {
    fn request(self) -> OverrideRequest {
        match self {
            Body::MarkExhausted { pool, prior } => OverrideRequest::MarkExhausted { pool, prior },
            Body::UndoState {
                pool,
                expected,
                prior,
            } => OverrideRequest::UndoState {
                pool,
                expected,
                prior,
            },
            Body::Set {
                pool,
                windows,
                hold,
                note,
            } => OverrideRequest::Set {
                pool,
                windows,
                state: None,
                hold,
                note,
            },
            Body::ForceState {
                pool,
                state,
                resets_at,
                hold,
                note,
            } => OverrideRequest::Set {
                pool,
                windows: Vec::new(),
                state: Some(StateRequest { state, resets_at }),
                hold,
                note,
            },
            Body::Clear {
                pool,
                window,
                scope_model,
                state,
            } => OverrideRequest::Clear {
                pool,
                window,
                scope_model,
                state,
            },
        }
    }
}

pub fn quota_override(ctx: &Arc<Ctx>, body: &[u8]) -> Reply {
    let request = match serde_json::from_slice::<Body>(body) {
        Ok(parsed) => parsed.request(),
        Err(e) => return Reply::error(400, &format!("invalid request body: {e}")),
    };
    let Some(env) = ctx.live.wake.quota_env() else {
        return Reply::error(503, "the collector is not ready");
    };
    let now = clock::now();
    let measured = match snapshot::measured(&ctx.state_root, env) {
        Ok(file) => file,
        Err(e) => return failed(&e),
    };
    let change = match request.check(&measured, now) {
        Ok(change) => change,
        Err(e) => return Reply::error(400, &e.to_string()),
    };
    let pool = change.pool().to_string();
    let guarded = matches!(change, OverrideChange::ReplaceState { .. });
    let policy = ctx
        .live
        .shared
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .policy
        .clone();
    match snapshot::commit_override(&ctx.state_root, change, now, &policy, env) {
        Ok(done) if guarded && done.history.is_empty() => {
            Reply::error(409, "the pool state override has changed")
        }
        Ok(done) => committed(ctx, &pool, &done),
        Err(e) => failed(&e),
    }
}

fn failed(e: &anyhow::Error) -> Reply {
    eprintln!("horch telemetry: quota override failed: {e:#}");
    Reply::error(500, "the override could not be saved")
}

fn committed(ctx: &Ctx, pool: &str, done: &CommittedOverride) -> Reply {
    let pools = quotacmd::assessed(&done.view).pools;
    let reading = pools.get(pool).cloned();
    {
        let mut shared = ctx
            .live
            .shared
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mut next = (*shared.snapshot).clone();
        next.pools = pools;
        shared.snapshot = Arc::new(next);
        shared.overrides = done.overrides.clone();
    }
    let seq = ctx.live.wake.bump();
    ctx.live.wake.wait_acked(seq, FRAME_WAIT);
    Reply::json(
        200,
        &json!({ "ok": true, "pool": pool, "reading": reading, "overrides": done.overrides }),
    )
}

pub fn refresh(ctx: &Arc<Ctx>, _body: &[u8]) -> Reply {
    match ctx.live.wake.ask_refresh().recv_timeout(REFRESH_WAIT) {
        Ok(Ok(generated_at)) => {
            Reply::json(200, &json!({ "ok": true, "generated_at": generated_at }))
        }
        Ok(Err(error)) => Reply::error(500, &format!("collector tick failed: {error}")),
        Err(RecvTimeoutError::Timeout) => Reply::json(202, &json!({ "ok": true, "pending": true })),
        Err(RecvTimeoutError::Disconnected) => Reply::error(503, "the collector stopped"),
    }
}

#[cfg(test)]
pub(super) mod kit {
    use std::io::{ErrorKind, Read, Write};
    use std::net::TcpStream;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::telemetry::collect::{Collector, Probing};
    use horch_core::telemetry::lock;
    use horch_core::usage::Locations;
    use serde_json::Value;

    use super::super::tests::write_token;
    use super::super::{server_file, start, Server, ServerInfo};
    use crate::cmd::telemetry::collector::{Live, Running};

    pub struct Kit {
        _tmp: tempfile::TempDir,
        pub state: PathBuf,
        pub info: ServerInfo,
        token: String,
        pub live: Live,
        server: Option<Server>,
        running: Option<Running>,
        ticker: Option<JoinHandle<()>>,
        stop: Arc<AtomicBool>,
    }

    impl Drop for Kit {
        fn drop(&mut self) {
            self.live.wake.close();
            self.stop.store(true, Ordering::SeqCst);
            self.server.take();
            if let Some(ticker) = self.ticker.take() {
                let _ = ticker.join();
            }
        }
    }

    fn locations(home: PathBuf) -> Locations {
        Locations {
            claude_projects: home.join(".claude/projects"),
            codex_sessions: home.join(".codex/sessions"),
            pi_sessions: home.join(".pi/agent/sessions"),
            opencode_db: home.join("opencode.db"),
            sqlite3: PathBuf::from("sqlite3"),
            home,
        }
    }

    pub fn kit_with(setup: impl FnOnce(&mut Collector, &Path)) -> Kit {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let env = MapEnv::new("/")
            .with("HOME", &tmp.path().join("home").to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_TELEMETRY_PORT", "0");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let loc = locations(tmp.path().join("home"));
        let now = horch_core::clock::now();
        let mut collector = Collector::open_in(&ctx, loc, Probing::Never, now).unwrap();
        setup(&mut collector, tmp.path());
        let held = lock::acquire(&state, &lock::this_process("2026-12-01T18:00:00Z", &ctx))
            .unwrap()
            .unwrap();
        let mut running = Running::new(collector, held);
        running.tick(now).unwrap();
        let live = running.live().clone();
        let server = start(&ctx, live.clone()).expect("the server starts");
        let text = std::fs::read_to_string(server_file(&state)).unwrap();
        Kit {
            info: serde_json::from_str(&text).unwrap(),
            token: write_token(&state),
            _tmp: tmp,
            state,
            live,
            server: Some(server),
            running: Some(running),
            ticker: None,
            stop: Arc::default(),
        }
    }

    pub fn kit() -> Kit {
        kit_with(|_, _| {})
    }

    impl Kit {
        pub fn start_headless(&mut self, fail: bool) {
            use crate::cmd::telemetry::collector::Waited;

            let mut running = self.running.take().unwrap();
            running.collector.fail_after_append = fail;
            let stop = self.stop.clone();
            let mut sub = self.live.wake.subscribe().unwrap();
            self.ticker = Some(std::thread::spawn(move || {
                crate::cmd::telemetry::collect_ticks(
                    running,
                    Duration::from_secs(3600),
                    &stop,
                    None,
                );
            }));
            assert!(matches!(
                sub.wait(Duration::from_secs(60)),
                Waited::Changed(_)
            ));
        }

        pub fn start_ticking(&mut self) {
            let mut running = self.running.take().expect("the kit ticks once");
            self.ticker = Some(std::thread::spawn(move || {
                while !running.live().wake.closed() {
                    let _ = running.tick(horch_core::clock::now());
                    std::thread::sleep(Duration::from_millis(20));
                }
            }));
        }

        fn connect(&self) -> TcpStream {
            let stream = TcpStream::connect(("127.0.0.1", self.info.port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_millis(100)))
                .unwrap();
            stream
        }

        pub fn post(&self, path: &str, body: &str) -> (u16, Value) {
            let port = self.info.port;
            let raw = format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
                 Origin: http://127.0.0.1:{port}\r\nX-Horch-Token: {}\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                self.token,
                body.len()
            );
            let mut stream = self.connect();
            stream.write_all(raw.as_bytes()).unwrap();
            let text = read_all(&mut stream, Duration::from_secs(60));
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            (
                status_of(head),
                serde_json::from_str(body).unwrap_or(Value::Null),
            )
        }

        pub fn stream(&self) -> Stream {
            let port = self.info.port;
            let mut tcp = self.connect();
            let raw = format!("GET /api/stream HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n");
            tcp.write_all(raw.as_bytes()).unwrap();
            let mut stream = Stream {
                tcp,
                buf: String::new(),
                head: String::new(),
            };
            stream.head = stream
                .until("\r\n\r\n", Duration::from_secs(60))
                .unwrap_or_default();
            stream
        }
    }

    fn status_of(head: &str) -> u16 {
        head.split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    fn read_all(stream: &mut TcpStream, limit: Duration) -> String {
        let until = Instant::now() + limit;
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        while Instant::now() < until {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => bytes.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub struct Stream {
        tcp: TcpStream,
        buf: String,
        pub head: String,
    }

    impl Stream {
        pub fn status(&self) -> u16 {
            status_of(&self.head)
        }

        fn read_some(&mut self) -> bool {
            let mut chunk = [0u8; 8192];
            match self.tcp.read(&mut chunk) {
                Ok(0) => false,
                Ok(n) => {
                    self.buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                    true
                }
                Err(e) => matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            }
        }

        fn until(&mut self, end: &str, limit: Duration) -> Option<String> {
            let deadline = Instant::now() + limit;
            loop {
                if let Some(at) = self.buf.find(end) {
                    let part = self.buf[..at].to_string();
                    self.buf.drain(..at + end.len());
                    return Some(part);
                }
                if Instant::now() >= deadline || !self.read_some() {
                    return None;
                }
            }
        }

        pub fn frame(&mut self, limit: Duration) -> Option<(u64, Value)> {
            let deadline = Instant::now() + limit;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let frame = self.until("\n\n", left)?;
                if let Some(parsed) = parse_frame(&frame) {
                    return Some(parsed);
                }
            }
        }
    }

    fn parse_frame(frame: &str) -> Option<(u64, Value)> {
        let mut lines = frame.lines();
        if lines.next()? != "event: snapshot" {
            return None;
        }
        let id = lines.next()?.strip_prefix("id: ")?.parse().ok()?;
        let data = lines.next()?.strip_prefix("data: ")?;
        Some((id, serde_json::from_str(data).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use horch_core::routing::quota_probe::ProbeBins;
    use horch_core::telemetry::collect::Collector;
    use serde_json::json;

    use super::kit::{kit, kit_with, Kit};

    const SET: &str = r#"{"action":"set","pool":"claude","windows":[{"window":"7d","scope_model":null,"used":0.85,"resets_at":null}],"hold":"until_probe","note":"settings page shows 85%"}"#;
    const MARK: &str = r#"{"action":"force_state","pool":"claude","state":"exhausted","hold":"pinned","note":"Marked exhausted"}"#;
    const TIGHT: &str = r#"{"action":"force_state","pool":"claude","state":"tight","hold":"pinned","note":"prior state"}"#;

    fn mark(k: &Kit) -> serde_json::Value {
        let (status, body) = k.post("/api/quota/override", MARK);
        assert_eq!(status, 200, "{body}");
        body["overrides"]["state_overrides"][0].clone()
    }

    fn undo(
        k: &Kit,
        expected: serde_json::Value,
        prior: serde_json::Value,
    ) -> (u16, serde_json::Value) {
        let body =
            json!({"action": "undo_state", "pool": "claude", "expected": expected, "prior": prior});
        k.post("/api/quota/override", &body.to_string())
    }

    #[test]
    fn undo_clears_only_the_marked_state() {
        let k = kit();
        let (_, set) = k.post("/api/quota/override", SET);
        let (status, body) = undo(&k, mark(&k), serde_json::Value::Null);
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["overrides"]["overrides"],
            set["overrides"]["overrides"]
        );
        assert_eq!(body["overrides"]["state_overrides"], json!([]));
    }

    #[test]
    fn undo_restores_the_exact_prior_state() {
        let k = kit();
        let (status, set) = k.post("/api/quota/override", TIGHT);
        assert_eq!(status, 200, "{set}");
        let prior = &set["overrides"]["state_overrides"][0];
        let (status, body) = undo(&k, mark(&k), prior.clone());
        assert_eq!(status, 200, "{body}");
        assert_eq!(&body["overrides"]["state_overrides"][0], prior);
    }

    #[test]
    fn undo_rejects_a_newer_state_override() {
        let k = kit();
        let marked = mark(&k);
        let (status, body) = k.post("/api/quota/override", TIGHT);
        assert_eq!(status, 200, "{body}");
        let (status, reply) = undo(&k, marked, serde_json::Value::Null);
        assert_eq!(status, 409, "{reply}");
        assert_eq!(
            k.live.shared.read().unwrap().overrides.state_overrides[0]
                .force_state
                .as_str(),
            "tight"
        );
    }

    #[test]
    fn refresh_reports_a_failed_tick() {
        let mut k = kit();
        k.start_headless(true);
        let (status, body) = k.post("/api/refresh", "");
        assert_eq!(status, 500, "{body}");
        assert!(body["error"]
            .as_str()
            .unwrap()
            .contains("stopping before the cursor save"));
    }

    #[test]
    fn refresh_wakes_a_headless_collector_with_a_long_interval() {
        let mut k = kit_with(probe_with_fake);
        k.start_headless(false);
        let (status, body) = k.post("/api/refresh", "");
        assert_eq!(status, 200, "{body}");
        assert!(body["generated_at"].is_string());
        assert_eq!(probe_stamps(&k).len(), 1);
    }

    #[test]
    fn a_set_writes_the_file_and_answers_the_merged_reading() {
        let k = kit();
        let (status, body) = k.post("/api/quota/override", SET);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ok"], true);
        assert_eq!(body["pool"], "claude");
        assert_eq!(body["overrides"]["overrides"][0]["used"], 0.85);
        let window = &body["reading"]["windows"][0];
        assert_eq!(
            (window["used"].clone(), window["manual"].clone()),
            (json!(0.85), json!(true))
        );
        let file = horch_core::telemetry::dir(&k.state).join("quota-overrides.json");
        assert!(std::fs::read_to_string(file).unwrap().contains("0.85"));
    }

    #[test]
    fn a_set_updates_the_shared_snapshot_before_it_answers() {
        let k = kit();
        assert_eq!(k.post("/api/quota/override", SET).0, 200);
        let shared = k.live.shared.read().unwrap();
        assert_eq!(shared.overrides.overrides.len(), 1);
        let claude = &shared.snapshot.pools["claude"];
        assert!(claude.windows.iter().any(|w| w.manual && w.used == 0.85));
    }

    #[test]
    fn force_state_and_clear_round_trip() {
        let k = kit();
        let force = r#"{"action":"force_state","pool":"claude","state":"exhausted","resets_at":null,"hold":"pinned","note":"Marked exhausted"}"#;
        let (status, body) = k.post("/api/quota/override", force);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["reading"]["state"], "exhausted");
        let clear = r#"{"action":"clear","pool":"claude","window":null,"scope_model":null}"#;
        let (status, body) = k.post("/api/quota/override", clear);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["overrides"]["state_overrides"], json!([]));
    }

    fn set_with(
        pool: &str,
        window: &str,
        used: &str,
        hold: &str,
        resets: &str,
        note: &str,
    ) -> String {
        format!(
            r#"{{"action":"set","pool":"{pool}","windows":[{{"window":"{window}","used":{used},"resets_at":{resets}}}],"hold":"{hold}","note":"{note}"}}"#
        )
    }

    #[test]
    fn each_invalid_field_is_a_400_that_names_it() {
        let k = kit();
        let long = "n".repeat(241);
        let cases = [
            (
                set_with("nosuch", "7d", "0.5", "pinned", "null", ""),
                "unknown pool",
            ),
            (
                set_with("claude", "7d", "1.5", "pinned", "null", ""),
                "used value",
            ),
            (
                set_with("claude", "7d", "1e400", "pinned", "null", ""),
                "request body",
            ),
            (
                set_with("claude", "7x", "0.5", "pinned", "null", ""),
                "invalid window",
            ),
            (
                set_with("claude", "7d", "0.5", "forever", "null", ""),
                "invalid hold",
            ),
            (
                set_with("claude", "7d", "0.5", "pinned", "\"tomorrow\"", ""),
                "reset time",
            ),
            (
                set_with("claude", "7d", "0.5", "pinned", "null", &long),
                "note",
            ),
            (
                r#"{"action":"force_state","pool":"claude","state":"dead","hold":"pinned"}"#.into(),
                "invalid state",
            ),
            (
                r#"{"action":"drop","pool":"claude"}"#.into(),
                "request body",
            ),
            ("not json".into(), "request body"),
        ];
        for (body, needle) in cases {
            let (status, got) = k.post("/api/quota/override", &body);
            assert_eq!(status, 400, "{body}");
            let error = got["error"].as_str().unwrap_or_default();
            assert!(error.contains(needle), "{body}: {error}");
        }
        assert!(k.live.shared.read().unwrap().overrides.overrides.is_empty());
    }

    #[test]
    fn an_override_over_64_kib_is_413() {
        let k = kit();
        let note = "n".repeat(super::super::security::BODY_LIMIT);
        let body = set_with("claude", "7d", "0.5", "pinned", "null", &note);
        assert_eq!(k.post("/api/quota/override", &body).0, 413);
    }

    fn probe_with_fake(c: &mut Collector, dir: &Path) {
        let missing = dir.join("no-such-binary");
        c.bins = ProbeBins {
            claude: missing.clone(),
            codex: missing.clone(),
            antigravity: missing.clone(),
            pi: missing.clone(),
            ollama: missing,
            codex_sessions: c.bins.codex_sessions.clone(),
            harnesses: Vec::new(),
            local_timeout: Duration::from_millis(50),
        };
        c.quota_env.probe_timeout = Some(Duration::from_secs(2));
    }

    fn probe_stamps(k: &Kit) -> BTreeSet<String> {
        let shared = k.live.shared.read().unwrap();
        let pools = shared.snapshot.pools.values();
        pools.filter_map(|p| p.probed_at.clone()).collect()
    }

    fn tick_count(k: &Kit) -> u64 {
        k.live.shared.read().unwrap().tick_count
    }

    fn wait_for_ticks(k: &Kit, count: u64) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while tick_count(k) < count {
            assert!(Instant::now() < deadline, "the tick thread did not tick");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_refresh_forces_1_probe_on_the_tick_thread() {
        let mut k = kit_with(probe_with_fake);
        let before = tick_count(&k);
        k.start_ticking();
        wait_for_ticks(&k, before + 2);
        assert!(probe_stamps(&k).is_empty(), "plain ticks do not probe");
        let (status, body) = k.post("/api/refresh", "");
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ok"], true);
        assert!(body["generated_at"].is_string());
        assert_eq!(probe_stamps(&k).len(), 1, "1 probe stamps every pool once");
    }
}
