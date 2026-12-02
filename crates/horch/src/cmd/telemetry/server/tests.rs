use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;

use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::telemetry::collect::{Collector, Probing};
use horch_core::usage::Locations;
use serde_json::Value;

use super::*;
use crate::cmd::telemetry::collector::Live;

pub fn info(port: u16) -> ServerInfo {
    ServerInfo {
        schema: 1,
        url: format!("http://127.0.0.1:{port}/"),
        host: "127.0.0.1".into(),
        port,
        pid: 1,
        pid_start: None,
        token: "0123456789abcdef0123456789abcdef".into(),
        started_at: "2026-12-01T18:00:00Z".into(),
    }
}

struct Fixture {
    _tmp: tempfile::TempDir,
    state: PathBuf,
    server: Option<Server>,
    info: ServerInfo,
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

fn serve() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let env = MapEnv::new("/")
        .with("HORCH_STATE_DIR", &state.to_string_lossy())
        .with("HORCH_TELEMETRY_PORT", "0");
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let loc = locations(tmp.path().join("home"));
    let collector =
        Collector::open_at(&state, loc, Probing::Never, horch_core::clock::now()).unwrap();
    let live = Live {
        shared: collector.shared(),
        wake: Arc::default(),
    };
    let server = start(&ctx, live).expect("the server starts");
    let text = std::fs::read_to_string(server_file(&state)).unwrap();
    Fixture {
        info: serde_json::from_str(&text).unwrap(),
        _tmp: tmp,
        state,
        server: Some(server),
    }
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
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Got {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        head: head.to_string(),
        body: body.to_string(),
    }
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
    let mut raw = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\nContent-Length: {}\r\n",
        f.info.port,
        body.len()
    );
    for (field, value) in headers {
        raw.push_str(&format!("{field}: {value}\r\n"));
    }
    raw.push_str("\r\n");
    raw.push_str(body);
    call(f.info.port, &raw)
}

fn good_post(f: &Fixture) -> Vec<(&'static str, String)> {
    vec![
        ("Origin", format!("http://127.0.0.1:{}", f.info.port)),
        ("X-Horch-Token", f.info.token.clone()),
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
fn the_server_file_is_private_and_names_the_bound_port() {
    let f = serve();
    assert_ne!(f.info.port, 0);
    assert_eq!(f.info.url, format!("http://127.0.0.1:{}/", f.info.port));
    assert_eq!(f.info.token.len(), 32);
    assert!(f.info.token.chars().all(|c| c.is_ascii_hexdigit()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(server_file(&f.state))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_stopped_server_removes_its_file() {
    let mut f = serve();
    assert!(server_file(&f.state).exists());
    drop(f.server.take());
    assert!(!server_file(&f.state).exists());
}

#[test]
fn the_page_carries_the_token_and_a_strict_policy() {
    let f = serve();
    let got = get(&f, "/");
    assert_eq!(got.status, 200);
    assert_eq!(got.header("Content-Type"), Some("text/html; charset=utf-8"));
    let csp = got.header("Content-Security-Policy").unwrap();
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(!csp.contains("unsafe-inline"), "{csp}");
    assert!(got.body.contains(&format!("content=\"{}\"", f.info.token)));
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
    for path in ["/api/series", "/api/stream", "/nope"] {
        let got = get(&f, path);
        assert_eq!(got.status, 404, "{path}");
        assert_eq!(got.json()["error"], "not found", "{path}");
    }
    let got = post_with(&f, "/api/refresh", &good_post(&f), "");
    assert_eq!(got.status, 404);
}

#[test]
fn a_post_needs_the_origin_and_the_token() {
    let f = serve();
    let foreign = vec![
        ("Origin", "http://evil.example".to_string()),
        ("X-Horch-Token", f.info.token.clone()),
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
