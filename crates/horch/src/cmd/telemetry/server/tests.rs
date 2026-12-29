use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::taskledger::model::{SearchKind, SkillStepReport};
use horch_core::taskledger::searches::{SearchHit, SearchRecord};
use horch_core::telemetry::collect::{Collector, Probing};
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::telemetry::query::skill_graph::{LoadSource, MeasuredLoad, SkillTelemetry};
use horch_core::usage::Locations;
use serde_json::Value;

use super::*;
use crate::cmd::telemetry::collector::{Live, SkillUsage};

mod hostile;

pub fn info(port: u16) -> ServerInfo {
    ServerInfo {
        schema: 1,
        url: format!("http://127.0.0.1:{port}/"),
        host: "127.0.0.1".into(),
        port,
        pid: 1,
        pid_start: None,
        started_at: "2026-12-01T18:00:00Z".into(),
    }
}

struct Fixture {
    _tmp: tempfile::TempDir,
    state: PathBuf,
    server: Option<Server>,
    info: ServerInfo,
    token: String,
    live: Live,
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

pub fn write_token(state: &Path) -> String {
    let text = std::fs::read_to_string(server_file(state)).unwrap();
    let info: ServerInfo = serde_json::from_str(&text).unwrap();
    let link = write_link(state, &info.url, &info.url).unwrap();
    let origin = format!("http://127.0.0.1:{}", info.port);
    let got = post_to(
        info.port,
        security::UNLOCK_PATH,
        &[("Origin", &origin)],
        &key_in(&link),
    );
    got.json()["token"].as_str().unwrap().to_string()
}

fn serve() -> Fixture {
    serve_with(IDLE)
}

fn serve_with(idle: Duration) -> Fixture {
    serve_in(tempfile::tempdir().unwrap(), idle)
}

fn serve_in(tmp: tempfile::TempDir, idle: Duration) -> Fixture {
    let state = tmp.path().join("state");
    let (server, live) = start_at(&tmp, &state, idle);
    let text = std::fs::read_to_string(server_file(&state)).unwrap();
    Fixture {
        info: serde_json::from_str(&text).unwrap(),
        token: write_token(&state),
        _tmp: tmp,
        state,
        server: Some(server),
        live,
    }
}

fn start_at(tmp: &tempfile::TempDir, state: &Path, idle: Duration) -> (Server, Live) {
    let env = MapEnv::new("/")
        .with("HOME", &tmp.path().join("home").to_string_lossy())
        .with("HORCH_STATE_DIR", &state.to_string_lossy())
        .with("HORCH_TELEMETRY_PORT", "0");
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let loc = locations(tmp.path().join("home"));
    let collector =
        Collector::open_in(&ctx, loc, Probing::Never, horch_core::clock::now()).unwrap();
    let live = Live {
        shared: collector.shared(),
        wake: Arc::default(),
    };
    let server = start_with(&ctx, live.clone(), idle).expect("the server starts");
    (server, live)
}

struct Got {
    status: u16,
    head: String,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (field, value) = line.split_once(':')?;
            field.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

fn call(port: u16, raw: &str) -> Got {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let end = find(&bytes, b"\r\n\r\n").unwrap_or(bytes.len());
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let body = bytes.get(end + 4..).unwrap_or_default();
    let mut got = Got {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        head,
        body: String::new(),
    };
    let body = match got.header("Transfer-Encoding") {
        Some("chunked") => unchunk(body),
        _ => body.to_vec(),
    };
    got.body = String::from_utf8_lossy(&body).into_owned();
    got
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes.windows(needle.len()).position(|w| w == needle)
}

fn unchunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line) = find(rest, b"\r\n") {
        let size = std::str::from_utf8(&rest[..line]).unwrap();
        let size = usize::from_str_radix(size.trim(), 16).unwrap();
        if size == 0 {
            break;
        }
        let start = line + 2;
        out.extend_from_slice(&rest[start..start + size]);
        rest = &rest[start + size + 2..];
    }
    out
}

fn get_as(port: u16, path: &str, host: &str) -> Got {
    call(
        port,
        &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
    )
}

fn get(f: &Fixture, path: &str) -> Got {
    get_as(f.info.port, path, &format!("127.0.0.1:{}", f.info.port))
}

fn post(f: &Fixture, path: &str, headers: &[(&str, &str)], body: &str) -> Got {
    post_to(f.info.port, path, headers, body)
}

fn post_to(port: u16, path: &str, headers: &[(&str, &str)], body: &str) -> Got {
    let mut raw = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\nContent-Length: {}\r\n",
        port,
        body.len()
    );
    for (field, value) in headers {
        raw.push_str(&format!("{field}: {value}\r\n"));
    }
    raw.push_str("\r\n");
    raw.push_str(body);
    call(port, &raw)
}

fn good_post(f: &Fixture) -> Vec<(&'static str, String)> {
    vec![
        ("Origin", format!("http://127.0.0.1:{}", f.info.port)),
        ("X-Horch-Token", f.token.clone()),
    ]
}

fn post_with(f: &Fixture, path: &str, headers: &[(&'static str, String)], body: &str) -> Got {
    let borrowed: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
    post(f, path, &borrowed, body)
}

#[test]
fn a_set_port_is_the_only_candidate() {
    assert_eq!(candidates(Some(0), Some(4695)), [0]);
    assert_eq!(candidates(Some(5000), None), [5000]);
}

#[test]
fn the_previous_port_comes_first_and_the_os_port_last() {
    let ports = candidates(None, Some(5123));
    assert_eq!(ports.first(), Some(&5123));
    assert_eq!(ports[1..11], (4690..=4699).collect::<Vec<_>>()[..]);
    assert_eq!(ports.last(), Some(&0));
    assert_eq!(candidates(None, None).first(), Some(&4690));
}

#[test]
fn bind_falls_through_a_held_port() {
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap().port();
    let (_http, port) = bind(&[taken, 0]).unwrap();
    assert_ne!(port, taken);
    assert_ne!(port, 0);
}

#[test]
fn the_server_file_and_the_key_socket_are_private_and_the_file_has_no_token() {
    let f = serve();
    assert_ne!(f.info.port, 0);
    assert_eq!(f.info.url, format!("http://127.0.0.1:{}/", f.info.port));
    assert_eq!(f.token.len(), 32);
    assert!(f.token.chars().all(|c| c.is_ascii_hexdigit()));
    let served = std::fs::read_to_string(server_file(&f.state)).unwrap();
    assert!(!served.contains(&f.token), "{served}");
    let key = key_socket::path(&f.state).unwrap();
    assert!(!key.starts_with(&f.state), "{}", key.display());
    #[cfg(unix)]
    for (path, want) in [
        (server_file(&f.state).as_path(), 0o600),
        (&key, 0o600),
        (key.parent().unwrap(), 0o700),
    ] {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, want, "{}", path.display());
    }
}

#[test]
fn a_stopped_server_removes_its_files() {
    let mut f = serve();
    let files = [server_file(&f.state), key_socket::path(&f.state).unwrap()];
    assert!(files.iter().all(|file| file.exists()), "{files:?}");
    drop(f.server.take());
    assert!(!files.iter().any(|file| file.exists()), "{files:?}");
}

fn unlock(f: &Fixture, origin: &str, body: &str) -> Got {
    post(f, security::UNLOCK_PATH, &[("Origin", origin)], body)
}

fn key_in(link: &str) -> String {
    let (_, key) = link.split_once("#key=").unwrap();
    serde_json::json!({ "key": key }).to_string()
}

#[test]
fn a_key_opens_the_page_for_writing_1_time() {
    let f = serve();
    let page = format!("{}?view=runs", f.info.url);
    let link = write_link(&f.state, &f.info.url, &page).unwrap();
    assert!(link.starts_with(&format!("{page}#key=")), "{link}");
    assert!(!link.contains(&f.token), "{link}");
    let body = key_in(&link);
    let own = format!("http://127.0.0.1:{}", f.info.port);
    for origin in ["http://evil.example", "http://127.0.0.1:1", "null"] {
        assert_eq!(unlock(&f, origin, &body).status, 403, "{origin}");
    }
    assert_eq!(post(&f, security::UNLOCK_PATH, &[], &body).status, 403);
    let got = unlock(&f, &own, &body);
    assert_eq!(got.status, 200, "{}", got.body);
    assert_eq!(got.json()["token"], f.token.as_str());
    assert_eq!(unlock(&f, &own, &body).status, 403, "a used key");
}

#[test]
fn a_wrong_key_gets_no_token() {
    let f = serve();
    let own = format!("http://127.0.0.1:{}", f.info.port);
    let old_server = key_in(&security::link(&f.info.url, PageLock::new().token()));
    let token = serde_json::json!({ "key": f.token }).to_string();
    for body in [
        old_server.as_str(),
        &token,
        r#"{"key":""}"#,
        r#"{"key":"é"}"#,
    ] {
        assert_eq!(unlock(&f, &own, body).status, 403, "{body}");
    }
    for body in ["", "{}", r#"{"key":1}"#] {
        assert_eq!(unlock(&f, &own, body).status, 400, "{body}");
    }
}

#[cfg(unix)]
#[test]
fn a_state_root_with_no_room_for_a_socket_serves_a_page_that_only_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("s".repeat(100));
    let server = start_at(&tmp, &state, IDLE).0;
    let text = std::fs::read_to_string(server_file(&state)).unwrap();
    let info: ServerInfo = serde_json::from_str(&text).unwrap();
    assert_eq!(server.url(), info.url);
    let host = format!("127.0.0.1:{}", info.port);
    assert_eq!(get_as(info.port, "/", &host).status, 200);
    assert_eq!(write_link(&state, &info.url, &info.url), None);
}

#[test]
fn a_changed_address_gets_no_key() {
    let f = serve();
    let other = "http://127.0.0.1:1/";
    assert_eq!(write_link(&f.state, other, other), None);
    let mut f = f;
    drop(f.server.take());
    assert_eq!(write_link(&f.state, &f.info.url, &f.info.url), None);
}

#[test]
fn the_accept_thread_ends_within_a_second_of_stop_without_a_connection() {
    let mut f = serve();
    let mut server = f.server.take().unwrap();
    let accept = server.accept.take().unwrap();
    server.stop.store(true, Ordering::SeqCst);
    let (ended, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || ended.send(accept.join().is_ok()));
    assert_eq!(wait.recv_timeout(Duration::from_secs(1)), Ok(true));
}

#[test]
fn the_page_carries_no_token_and_a_strict_policy() {
    let f = serve();
    let got = get(&f, "/");
    assert_eq!(got.status, 200);
    assert_eq!(got.header("Content-Type"), Some("text/html; charset=utf-8"));
    let csp = got.header("Content-Security-Policy").unwrap();
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(!csp.contains("unsafe-inline"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert!(!got.body.contains(&f.token));
}

#[test]
fn every_reply_has_the_safety_headers() {
    let f = serve();
    for path in ["/", "/assets/app.js", "/api/snapshot", "/nope"] {
        let got = get(&f, path);
        assert_eq!(
            got.header("X-Content-Type-Options"),
            Some("nosniff"),
            "{path}"
        );
        assert_eq!(got.header("Cache-Control"), Some("no-store"), "{path}");
        assert_eq!(got.header("Access-Control-Allow-Origin"), None, "{path}");
    }
}

fn read_kept_reply(stream: &mut TcpStream) -> std::io::Result<u16> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let got = Got {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        head,
        body: String::new(),
    };
    let length = got.header("Content-Length").and_then(|n| n.parse().ok());
    let mut body = vec![0u8; length.unwrap_or(0)];
    stream.read_exact(&mut body)?;
    Ok(got.status)
}

fn connect_under_load(port: u16, count: usize) -> Vec<TcpStream> {
    let busy = Arc::new(AtomicBool::new(true));
    let spinners: Vec<_> = (0..32)
        .map(|_| {
            let busy = Arc::clone(&busy);
            std::thread::spawn(move || while busy.load(Ordering::Relaxed) {})
        })
        .collect();
    let streams = (0..count)
        .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
        .collect();
    std::thread::sleep(Duration::from_millis(200));
    busy.store(false, Ordering::Relaxed);
    for spinner in spinners {
        spinner.join().unwrap();
    }
    streams
}

fn ask_each(streams: &mut [TcpStream], port: u16) {
    let raw = format!("GET /assets/app.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    for stream in streams.iter_mut() {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
    }
    for (n, stream) in streams.iter_mut().enumerate() {
        let status = read_kept_reply(stream).ok();
        assert_eq!(status, Some(200), "connection {n} got no reply in 5 s");
    }
}

#[test]
fn every_connection_of_a_burst_is_served_while_the_others_stay_open() {
    for _ in 0..5 {
        let f = serve();
        let port = f.info.port;
        let mut streams = connect_under_load(port, 16);
        ask_each(&mut streams, port);
        ask_each(&mut streams, port);
    }
}

#[test]
fn a_foreign_host_is_refused() {
    let f = serve();
    let port = f.info.port;
    for host in ["evil.example:{port}", "127.0.0.1:1", "localhost"] {
        let got = get_as(port, "/", &host.replace("{port}", &port.to_string()));
        assert_eq!(got.status, 403, "{host}");
        assert_eq!(got.json()["error"], "invalid Host header");
    }
    assert_eq!(get_as(port, "/", &format!("LOCALHOST:{port}")).status, 200);
}

#[test]
fn assets_serve_with_their_type_and_refuse_a_parent_path() {
    let f = serve();
    let got = get(&f, "/assets/views/overview.js");
    assert_eq!(got.status, 200);
    assert_eq!(
        got.header("Content-Type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        get(&f, "/assets/styles.css").header("Content-Type"),
        Some("text/css; charset=utf-8")
    );
    assert_eq!(get(&f, "/assets/../x").status, 404);
    assert_eq!(get(&f, "/assets/missing.js").status, 404);
}

#[test]
fn the_snapshot_route_answers_every_section() {
    let f = serve();
    let got = get(&f, "/api/snapshot");
    assert_eq!(got.status, 200);
    assert_eq!(got.header("Content-Type"), Some("application/json"));
    let body = got.json();
    for key in ["snapshot", "overrides", "server", "filter_options"] {
        assert!(body.get(key).is_some(), "{key}");
    }
    assert_eq!(body["server"]["port"], f.info.port);
    assert_eq!(body["server"]["files"].as_array().unwrap().len(), 7);
    assert_eq!(body["filter_options"]["pools"][0], "claude");
    assert!(body["server"]["data_coverage"]
        .get("invocations_complete_since")
        .is_some());
}

#[test]
fn unfilled_routes_answer_404_json() {
    let f = serve();
    for path in ["/api/unknown", "/nope"] {
        let got = get(&f, path);
        assert_eq!(got.status, 404, "{path}");
        assert_eq!(got.json()["error"], "not found", "{path}");
    }
}

#[test]
fn a_post_needs_the_origin_and_the_token() {
    let f = serve();
    let foreign = vec![
        ("Origin", "http://evil.example".to_string()),
        ("X-Horch-Token", f.token.clone()),
    ];
    let wrong = vec![
        ("Origin", format!("http://127.0.0.1:{}", f.info.port)),
        ("X-Horch-Token", "f".repeat(32)),
    ];
    let no_token = good_post(&f)[..1].to_vec();
    let no_origin = good_post(&f)[1..].to_vec();
    for headers in [foreign, wrong, no_token, no_origin] {
        let got = post_with(&f, "/api/unknown", &headers, "{}");
        assert_eq!(got.status, 403, "{headers:?}");
        assert_eq!(got.json()["error"], "forbidden");
    }
    assert_eq!(
        post_with(&f, "/api/unknown", &good_post(&f), "{}").status,
        404
    );
}

#[test]
fn a_post_over_64_kib_is_refused() {
    let f = serve();
    let body = "x".repeat(security::BODY_LIMIT + 1);
    let got = post_with(&f, "/api/refresh", &good_post(&f), &body);
    assert_eq!(got.status, 413);
}

#[test]
fn another_method_is_not_allowed() {
    let f = serve();
    let raw = format!(
        "DELETE / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        f.info.port
    );
    assert_eq!(call(f.info.port, &raw).status, 405);
}

#[test]
fn the_token_compare_checks_every_byte() {
    assert!(security::same_bytes(b"abc", b"abc"));
    assert!(!security::same_bytes(b"abc", b"abd"));
    assert!(!security::same_bytes(b"abc", b"ab"));
}

const RANGE: &str = "from=2026-11-30T00:00:00Z&to=2026-12-01T00:00:00Z";

fn skill_record() -> horch_core::execution::legacy::Record {
    horch_core::execution::legacy::Record {
        record_id: "r1".into(),
        tier: "rust-developer".into(),
        role: "rust-developer-1".into(),
        task_id: Some("T-1".into()),
        created_at: "2026-11-30T10:00:00Z".into(),
        updated_at: "2026-11-30T11:00:00Z".into(),
        finished_at: Some("2026-11-30T11:00:00Z".into()),
        ..Default::default()
    }
}

fn tdd_load() -> MeasuredLoad {
    MeasuredLoad {
        id: "load-1".into(),
        ts: "2026-11-30T10:30:00Z".into(),
        skill: "tdd".into(),
        source: LoadSource::SkillsRead,
        role: Some("rust-developer-1".into()),
        task_id: Some("T-1".into()),
        record_id: Some("r1".into()),
    }
}

fn write_test_done() -> SkillStepReport {
    SkillStepReport {
        task_id: "T-1".into(),
        attempt: 1,
        worker_id: None,
        persona: None,
        skill_id: "tdd".into(),
        step_id: "write-test".into(),
        status: "done".into(),
        note: None,
        recorded_at: "2026-11-30T10:40:00Z".into(),
    }
}

fn serve_skill_usage() -> Fixture {
    let f = serve();
    let sources = [LoadSource::SkillsRead];
    f.live.wake.skill_graph.set_usage(SkillUsage {
        telemetry: SkillTelemetry::new(&[skill_record()], [tdd_load()], &sources),
        steps: vec![write_test_done()],
        searches: vec![
            offer(SearchKind::Skill, "tdd"),
            offer(SearchKind::Teammate, "rust-developer"),
        ],
    });
    f
}

fn offer(kind: SearchKind, result_id: &str) -> SearchRecord {
    SearchRecord {
        search_id: 1,
        at: "2026-11-30T10:20:00Z".into(),
        kind: kind.as_str().into(),
        source: "skills_search".into(),
        run_id: None,
        run_slug: None,
        task_id: Some("T-1".into()),
        worker_id: None,
        role: Some("rust-developer-1".into()),
        persona: None,
        project: None,
        workspace: Some("w1".into()),
        query_terms: 1,
        query_sha256: "0".into(),
        hits: vec![SearchHit {
            rank: 1,
            result_id: result_id.into(),
            score: 1.0,
            hit_class: None,
            in_start_together: false,
            followed_at: None,
            followed_via: None,
        }],
    }
}

#[test]
fn the_skill_graph_routes_count_the_searches_that_offered_and_the_ones_followed() {
    let f = serve_skill_usage();
    let mut spawn = Invocation::new(
        "rust-developer".into(),
        InvocationMode::Fresh,
        InvokedBy::Orchestrator,
    );
    spawn.ts = "2026-11-30T10:25:00Z".into();
    spawn.outcome = InvocationOutcome::Spawned;
    spawn.workspace = Some("w1".into());
    f.live.shared.write().unwrap().invocations = vec![spawn];
    let followed = serde_json::json!({ "offered": 1, "followed": 1 });
    let ignored = serde_json::json!({ "offered": 0, "followed": 0 });
    for (route, expected) in [
        ("skill/tdd", &followed),
        ("skill/check", &ignored),
        ("teammate/rust%2Ddeveloper", &followed),
        ("teammate/sonnet", &ignored),
    ] {
        let body = ok_json(&f, &format!("/api/skill-graph/{route}?{RANGE}"));
        assert_eq!(&body["searches"], expected, "{route}");
    }
}

fn ok_json(f: &Fixture, path: &str) -> Value {
    let got = get(f, path);
    assert_eq!(got.status, 200, "{path}: {}", got.body);
    assert_eq!(got.header("Content-Type"), Some("application/json"));
    got.json()
}

fn names(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {value}"))
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

#[test]
fn the_skill_graph_summary_answers_counts_and_pickers_with_0_sessions() {
    let f = serve();
    for path in [
        "/api/skill-graph/summary".to_string(),
        format!("/api/skill-graph/summary?{RANGE}"),
    ] {
        let body = ok_json(&f, &path);
        for key in ["teammates", "skills", "links", "stale", "missing", "loads"] {
            assert!(body[key].is_u64(), "{path}: {key} in {body}");
        }
        assert_eq!(body["sessions"], 0, "{path}");
        for severity in ["high", "medium", "low"] {
            assert!(body["gaps"][severity].is_u64(), "{path}: {severity}");
        }
        assert!(names(&body["teammate_names"]).contains(&"rust-developer"));
        assert!(names(&body["skill_ids"]).contains(&"tdd"));
        assert!(body["from"].is_string() && body["to"].is_string(), "{body}");
    }
    let body = ok_json(&f, &format!("/api/skill-graph/summary?{RANGE}"));
    assert_eq!(body["from"], "2026-11-30T00:00:00Z");
}

#[test]
fn the_skill_graph_teammate_route_answers_links_with_load_rates() {
    let f = serve_skill_usage();
    let body = ok_json(
        &f,
        &format!("/api/skill-graph/teammate/rust%2Ddeveloper?{RANGE}"),
    );
    assert_eq!(body["name"], "rust-developer");
    assert_eq!(body["sessions"], 1);
    assert!(body["categories"].is_array(), "{body}");
    let links = body["links"].as_array().unwrap();
    let tdd = links
        .iter()
        .find(|l| l["skill"] == "tdd")
        .expect("a tdd link");
    for key in ["link_type", "strength", "class", "when"] {
        assert!(!tdd[key].is_null(), "{key} in {tdd}");
    }
    assert_eq!(
        (
            &tdd["load_count"],
            &tdd["eligible_sessions"],
            &tdd["load_rate"]
        ),
        (&1.into(), &1.into(), &1.0.into())
    );
    assert!(body["skills"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == "tdd"));
    assert!(body["findings"].is_array());
}

#[test]
fn the_skill_graph_skill_route_answers_steps_with_report_rates() {
    let f = serve_skill_usage();
    let body = ok_json(&f, &format!("/api/skill-graph/skill/tdd?{RANGE}"));
    assert_eq!(body["id"], "tdd");
    for key in ["intent", "kind", "digest"] {
        assert!(body[key].is_string(), "{key} in {body}");
    }
    assert!(body.as_object().unwrap().contains_key("category"), "{body}");
    for key in [
        "triggers",
        "teammates",
        "incoming",
        "outgoing",
        "scenes",
        "topics",
        "findings",
    ] {
        assert!(body[key].is_array(), "{key} in {body}");
    }
    let teammates = body["teammates"].as_array().unwrap();
    let rust = teammates
        .iter()
        .find(|t| t["teammate"] == "rust-developer")
        .unwrap();
    assert_eq!(rust["load_rate"], 1.0);
    let steps = body["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["steps"].as_array().unwrap());
    let write = steps
        .into_iter()
        .find(|s| s["id"] == "write-test")
        .expect("step write-test");
    assert_eq!(
        (&write["reports"]["tasks"], &write["reports"]["done"]),
        (&1.into(), &1.into())
    );
}

#[test]
fn an_unknown_teammate_or_skill_gives_404_and_an_empty_name_gives_400() {
    let f = serve();
    for (path, name) in [
        ("/api/skill-graph/teammate/nobody", "nobody"),
        ("/api/skill-graph/skill/no-such-skill", "no-such-skill"),
    ] {
        let got = get(&f, path);
        assert_eq!(got.status, 404, "{path}: {}", got.body);
        assert!(
            got.json()["error"].as_str().unwrap().contains(name),
            "{path}: {}",
            got.body
        );
    }
    for path in [
        "/api/skill-graph/teammate/",
        "/api/skill-graph/skill/",
        "/api/skill-graph/skill/%zz",
    ] {
        assert_eq!(get(&f, path).status, 400, "{path}");
    }
    assert_eq!(get(&f, "/api/skill-graph/nothing").status, 404);
}

fn serve_with_gaps() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let teammates = tmp.path().join("home/.config/horch/teammates");
    let operator = tmp.path().join("operator-skills");
    std::fs::create_dir_all(&teammates).unwrap();
    std::fs::create_dir_all(operator.join("plain")).unwrap();
    std::fs::write(
        operator.join("plain/SKILL.md"),
        "---\nname: plain\ndescription: A skill with no graph.\n---\n# Plain\n",
    )
    .unwrap();
    std::fs::write(
        teammates.join("scout.md"),
        format!(
            "---\nname: scout\nbrief_description: A test teammate.\nagent: claude\nmodel: opus\n\
             skills: [tdd, debug, check, handoff, no-such-skill]\n\
             operator_skills: {{dir: \"{}\", names: [plain]}}\n---\nbody\n",
            operator.display()
        ),
    )
    .unwrap();
    serve_in(tmp, IDLE)
}

fn gap_rows(f: &Fixture, query: &str) -> Vec<Value> {
    let body = ok_json(f, &format!("/api/skill-graph/gaps?{query}{RANGE}"));
    body["gaps"].as_array().unwrap().clone()
}

fn rows_where(rows: &[Value], key: &str, want: &str) -> Vec<Value> {
    rows.iter().filter(|g| g[key] == want).cloned().collect()
}

#[test]
fn the_skill_graph_gaps_route_ranks_and_filters_gaps() {
    let f = serve_with_gaps();
    let all = gap_rows(&f, "");
    let user: Vec<(&str, &str)> = all
        .iter()
        .filter(|g| g["origin"] == "user")
        .map(|g| (g["severity"].as_str().unwrap(), g["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        user,
        [
            ("high", "unknown_skill"),
            ("medium", "missing_graph"),
            ("low", "overloaded_expected"),
        ]
    );
    let ranked: Vec<Value> = ["high", "medium", "low"]
        .iter()
        .flat_map(|s| rows_where(&all, "severity", s))
        .collect();
    assert_eq!(all, ranked);
    assert_eq!(gap_rows(&f, ""), all);

    assert_eq!(
        gap_rows(&f, "severity=medium&"),
        rows_where(&all, "severity", "medium")
    );
    assert_eq!(
        gap_rows(&f, "kind=unknown_skill&"),
        rows_where(&all, "kind", "unknown_skill")
    );
    let plain = rows_where(&all, "skill", "plain");
    assert_eq!(plain.len(), 1, "{all:?}");
    assert_eq!(gap_rows(&f, "skill=plain&"), plain);
    assert_eq!(gap_rows(&f, "teammate=scout&skill=plain&"), plain);
    assert!(gap_rows(&f, "teammate=rust-developer&skill=plain&").is_empty());
}

#[test]
fn a_bad_skill_graph_filter_gives_400_that_names_it() {
    let f = serve();
    let cases = [
        ("/api/skill-graph/gaps?severity=urgent", "urgent"),
        ("/api/skill-graph/gaps?from=yesterday", "yesterday"),
        ("/api/skill-graph/summary?to=soon", "soon"),
        (
            "/api/skill-graph/gaps?from=2026-12-01T00:00:00Z&to=2026-11-01T00:00:00Z",
            "from",
        ),
    ];
    for (path, named) in cases {
        let got = get(&f, path);
        assert_eq!(got.status, 400, "{path}: {}", got.body);
        let message = got.json()["error"].as_str().unwrap().to_string();
        assert!(message.contains(named), "{path}: {message}");
    }
}

#[test]
fn a_foreign_host_is_refused_on_the_skill_graph_routes() {
    let f = serve();
    let port = f.info.port;
    for path in [
        "/api/skill-graph/summary",
        "/api/skill-graph/teammate/rust-developer",
        "/api/skill-graph/skill/tdd",
        "/api/skill-graph/gaps",
    ] {
        let got = get_as(port, path, "evil.example");
        assert_eq!(got.status, 403, "{path}");
        assert_eq!(got.json()["error"], "invalid Host header");
    }
}
