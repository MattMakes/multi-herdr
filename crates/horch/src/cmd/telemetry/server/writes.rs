use std::sync::{Arc, PoisonError};
use std::time::Duration;

use horch_core::clock;
use horch_core::routing::quota_override::{OverrideRequest, StateRequest, WindowRequest};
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
    let policy = ctx
        .live
        .shared
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .policy
        .clone();
    match snapshot::commit_override(&ctx.state_root, change, now, &policy, env) {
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
    let wake = &ctx.live.wake;
    let ticket = wake.ask_refresh();
    if !wake.wait_refreshed(ticket, REFRESH_WAIT) {
        return Reply::json(202, &json!({ "ok": true, "pending": true }));
    }
    let shared = ctx
        .live
        .shared
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    Reply::json(
        200,
        &json!({ "ok": true, "generated_at": shared.snapshot.generated_at }),
    )
}

#[cfg(test)]
pub(super) mod kit {
    use std::io::{ErrorKind, Read, Write};
    use std::net::TcpStream;
    use std::path::{Path, PathBuf};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::telemetry::collect::{Collector, Probing};
    use horch_core::telemetry::lock;
    use horch_core::usage::Locations;
    use serde_json::Value;

    use super::super::{server_file, start, Server, ServerInfo};
    use crate::cmd::telemetry::collector::{Live, Running};

    pub struct Kit {
        pub tmp: tempfile::TempDir,
        pub state: PathBuf,
        pub info: ServerInfo,
        pub live: Live,
        server: Option<Server>,
        running: Option<Running>,
        ticker: Option<JoinHandle<()>>,
    }

    impl Drop for Kit {
        fn drop(&mut self) {
            self.live.wake.close();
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
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_TELEMETRY_PORT", "0");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let loc = locations(tmp.path().join("home"));
        let now = horch_core::clock::now();
        let mut collector = Collector::open_at(&state, loc, Probing::Never, now).unwrap();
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
            tmp,
            state,
            live,
            server: Some(server),
            running: Some(running),
            ticker: None,
        }
    }

    pub fn kit() -> Kit {
        kit_with(|_, _| {})
    }

    impl Kit {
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
                self.info.token,
                body.len()
            );
            let mut stream = self.connect();
            stream.write_all(raw.as_bytes()).unwrap();
            let text = read_all(&mut stream, Duration::from_secs(20));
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
                .until("\r\n\r\n", Duration::from_secs(5))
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
    use std::path::Path;
    use std::time::Duration;

    use horch_core::routing::quota_probe::ProbeBins;
    use horch_core::telemetry::collect::Collector;
    use serde_json::json;

    use super::kit::{kit, kit_with};

    const SET: &str = r#"{"action":"set","pool":"claude","windows":[{"window":"7d","scope_model":null,"used":0.85,"resets_at":null}],"hold":"until_probe","note":"settings page shows 85%"}"#;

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

    fn fake_claude(dir: &Path) -> std::path::PathBuf {
        let bin = dir.join("fake-claude");
        let log = dir.join("probes.log");
        let script = format!("#!/bin/sh\necho probe >> '{}'\nexit 1\n", log.display());
        std::fs::write(&bin, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    fn probe_with_fake(c: &mut Collector, dir: &Path) {
        let missing = dir.join("no-such-binary");
        c.bins = ProbeBins {
            claude: fake_claude(dir),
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

    fn probes(dir: &Path) -> usize {
        std::fs::read_to_string(dir.join("probes.log")).map_or(0, |t| t.lines().count())
    }

    #[test]
    fn a_refresh_forces_1_probe_on_the_tick_thread() {
        let mut k = kit_with(probe_with_fake);
        k.start_ticking();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(probes(k.tmp.path()), 0, "plain ticks do not probe");
        let (status, body) = k.post("/api/refresh", "");
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ok"], true);
        assert!(body["generated_at"].is_string());
        assert_eq!(probes(k.tmp.path()), 1);
    }
}
