#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::Duration;

use horch_e2e::harness::{self, fixtures, Harness};
use serde_json::Value;

const POSTS: [&str; 2] = ["/api/quota/override", "/api/refresh"];
const SET_80: &str = r#"{"action":"set","pool":"claude","windows":[{"window":"7d","used":0.8}]}"#;
const LIMIT: usize = 64 * 1024;

type Headers = Vec<(String, String)>;

struct Collector {
    child: Child,
}

impl Collector {
    fn start(h: &Harness) -> Collector {
        let child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starting horch telemetry");
        Collector { child }
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let pid = self.child.id();
            if let Some(started) = horch_core::procid::start_time(pid) {
                horch_core::procid::signal_same(pid, started, libc::SIGTERM);
            }
            let _ = self.child.wait();
        }
    }
}

struct Served {
    collector: Collector,
    state: PathBuf,
    port: u16,
    token: String,
}

struct Resp {
    status: u16,
    head: String,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }

    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|line| {
            let (field, value) = line.split_once(':')?;
            field
                .eq_ignore_ascii_case(name)
                .then(|| value.trim().to_string())
        })
    }

    fn field_names(&self) -> Vec<String> {
        self.head
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once(':'))
            .map(|(field, _)| field.to_ascii_lowercase())
            .collect()
    }
}

fn parse(text: &str) -> Resp {
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    Resp {
        status: status.unwrap_or(0),
        head: head.to_string(),
        body: body.to_string(),
    }
}

fn send(port: u16, method: &str, path: &str, headers: &Headers, body: &str) -> Resp {
    let mut raw = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    raw.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    parse(&String::from_utf8_lossy(&bytes))
}

fn field(name: &str, value: impl Into<String>) -> (String, String) {
    (name.to_string(), value.into())
}

fn local(s: &Served) -> Headers {
    vec![field("Host", format!("127.0.0.1:{}", s.port))]
}

fn credentials(s: &Served) -> Headers {
    vec![
        field("Host", format!("127.0.0.1:{}", s.port)),
        field("Origin", format!("http://127.0.0.1:{}", s.port)),
        field("X-Horch-Token", s.token.clone()),
    ]
}

fn amend(base: &Headers, name: &str, value: Option<&str>) -> Headers {
    let mut out: Headers = base
        .iter()
        .filter(|(field, _)| !field.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    if let Some(value) = value {
        out.push(field(name, value));
    }
    out
}

fn get(s: &Served, path: &str) -> Resp {
    send(s.port, "GET", path, &local(s), "")
}

fn body_for(path: &str) -> &'static str {
    if path == "/api/refresh" {
        ""
    } else {
        SET_80
    }
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h
}

fn read_info(h: &Harness) -> Value {
    let file = h.state.join("telemetry/server.json");
    harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    })
}

fn serve(h: &Harness) -> Served {
    let collector = Collector::start(h);
    let info = read_info(h);
    let port = u16::try_from(info["port"].as_u64().unwrap()).unwrap();
    let served = Served {
        collector,
        state: h.state.clone(),
        port,
        token: harness::page_token(&h.state, port),
    };
    harness::wait_for("a snapshot after 1 tick", || {
        let got = get(&served, "/api/snapshot");
        let body: Value = serde_json::from_str(&got.body).ok()?;
        (got.status == 200 && body["server"]["tick_count"].as_u64()? >= 1).then_some(())
    });
    served
}

fn overrides_file(s: &Served) -> PathBuf {
    s.state.join("telemetry/quota-overrides.json")
}

fn assert_forbidden(got: &Resp, what: &str) {
    assert_eq!(got.status, 403, "{what}: {}", got.body);
    assert!(got.json()["error"].is_string(), "{what}: {}", got.body);
}

fn refused_credentials(s: &Served) -> Vec<(&'static str, Headers)> {
    let full = credentials(s);
    let wrong = "f".repeat(32);
    let origin = |value: &str| amend(&full, "Origin", Some(value));
    let port = s.port;
    vec![
        ("no token", amend(&full, "X-Horch-Token", None)),
        ("wrong token", amend(&full, "X-Horch-Token", Some(&wrong))),
        ("empty token", amend(&full, "X-Horch-Token", Some(""))),
        (
            "a prefix of the token",
            amend(&full, "X-Horch-Token", Some(&s.token[..31])),
        ),
        ("no origin", amend(&full, "Origin", None)),
        ("a foreign origin", origin("http://evil.example")),
        (
            "a foreign origin with the port",
            origin(&format!("http://evil.example:{port}")),
        ),
        (
            "another port",
            origin(&format!("http://127.0.0.1:{}", port ^ 1)),
        ),
        ("https", origin(&format!("https://127.0.0.1:{port}"))),
        ("a null origin", origin("null")),
        (
            "a foreign host",
            amend(&full, "Host", Some(&format!("evil.example:{port}"))),
        ),
        (
            "a host with another port",
            amend(&full, "Host", Some("127.0.0.1:1")),
        ),
        (
            "a host without a port",
            amend(&full, "Host", Some("127.0.0.1")),
        ),
        ("no credentials", local(s)),
    ]
}

#[test]
fn a_post_without_the_right_credentials_gets_403_and_changes_nothing() {
    let h = world("tsec-403");
    let s = serve(&h);
    for path in POSTS {
        for (what, headers) in refused_credentials(&s) {
            let got = send(s.port, "POST", path, &headers, body_for(path));
            assert_forbidden(&got, &format!("{path} with {what}"));
        }
    }
    assert!(
        !overrides_file(&s).exists(),
        "a refused request wrote an override"
    );
    assert!(get(&s, "/api/snapshot").json()["overrides"]["overrides"]
        .as_array()
        .unwrap()
        .is_empty());
}

fn quoted_values(text: &str) -> Vec<String> {
    text.split('"').skip(1).step_by(2).map(Into::into).collect()
}

#[test]
fn nothing_in_the_page_or_in_server_json_can_write() {
    let h = world("tsec-open");
    let s = serve(&h);
    let page = get(&s, "/").body;
    let info = std::fs::read_to_string(h.state.join("telemetry/server.json")).unwrap();
    for value in [quoted_values(&page), quoted_values(&info)].concat() {
        let headers = amend(&credentials(&s), "X-Horch-Token", Some(&value));
        let got = send(s.port, "POST", "/api/quota/override", &headers, SET_80);
        assert_forbidden(&got, &value);
    }
    assert!(!overrides_file(&s).exists());
}

fn with_a_browser(name: &str) -> Harness {
    let mut h = world(name);
    let browser = h.root.join("browser");
    let opened = h.root.join("opened");
    let script = format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", opened.display());
    std::fs::write(&browser, script).unwrap();
    std::fs::set_permissions(&browser, std::fs::Permissions::from_mode(0o755)).unwrap();
    h.set("HORCH_BROWSER_BIN", browser.to_string_lossy());
    h
}

fn open_page(h: &Harness) -> (std::process::Output, String) {
    let out = h.run(&["telemetry", "open"]);
    assert!(out.status.success(), "{out:?}");
    let opened = std::fs::read_to_string(h.root.join("opened")).unwrap();
    (out, opened)
}

fn unlock(s: &Served, key: &str) -> Resp {
    let headers = amend(&credentials(s), "X-Horch-Token", None);
    let body = serde_json::json!({ "key": key }).to_string();
    send(s.port, "POST", "/api/unlock", &headers, &body)
}

#[test]
fn telemetry_open_gives_the_browser_a_key_that_works_1_time() {
    let h = with_a_browser("tsec-key");
    let s = serve(&h);
    let (out, link) = open_page(&h);
    let address = format!("http://127.0.0.1:{}/", s.port);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), address);
    assert!(out.stderr.is_empty(), "{out:?}");
    let key = link.strip_prefix(&format!("{address}#key=")).unwrap();

    let got = unlock(&s, key);
    assert_eq!(got.status, 200, "{}", got.body);
    let token = got.json()["token"].as_str().unwrap().to_string();
    let headers = amend(&credentials(&s), "X-Horch-Token", Some(&token));
    let written = send(s.port, "POST", "/api/quota/override", &headers, SET_80);
    assert_eq!(written.status, 200, "{}", written.body);
    assert_forbidden(&unlock(&s, key), "a used key");
}

#[test]
fn no_file_holds_the_write_token_or_a_key() {
    let h = with_a_browser("tsec-disk");
    let s = serve(&h);
    let (_, link) = open_page(&h);
    std::fs::remove_file(h.root.join("opened")).unwrap();
    let key = link.split_once("#key=").unwrap().1;
    let mut files = Vec::new();
    harness::walk(&h.root, &mut files);
    files.retain(|file| file.symlink_metadata().is_ok_and(|kind| kind.is_file()));
    assert!(files.contains(&h.state.join("telemetry/server.json")));
    for file in files {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        for secret in [s.token.as_str(), key] {
            assert!(!text.contains(secret), "{} holds it", file.display());
        }
    }
}

#[test]
fn telemetry_open_gives_no_key_to_a_changed_address() {
    let h = with_a_browser("tsec-moved");
    let _s = serve(&h);
    let file = h.state.join("telemetry/server.json");
    let mut info = read_info(&h);
    info["url"] = "http://127.0.0.1:1/".into();
    std::fs::write(&file, info.to_string()).unwrap();
    let (out, link) = open_page(&h);
    assert_eq!(link, "http://127.0.0.1:1/");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("this page only reads"), "{said}");
}

#[test]
fn a_focus_post_without_the_right_credentials_gets_403_and_calls_no_pane_host() {
    let h = world("tsec-focus");
    let s = serve(&h);
    let body = r#"{"record_id":"rec-o1"}"#;
    for (what, headers) in refused_credentials(&s) {
        let got = send(s.port, "POST", "/api/focus", &headers, body);
        assert_forbidden(&got, &format!("/api/focus with {what}"));
    }
    assert_eq!(get(&s, "/api/focus").status, 404, "a GET reached the route");
    let focused: Vec<Value> = h
        .calls_of("herdr")
        .into_iter()
        .filter(|call| call["argv"][1] == "focus")
        .collect();
    assert_eq!(focused, Vec::<Value>::new());
}

#[test]
fn a_post_with_the_host_origin_and_token_gets_200_on_both_routes() {
    let h = world("tsec-200");
    let s = serve(&h);
    for path in POSTS {
        let got = send(s.port, "POST", path, &credentials(&s), body_for(path));
        assert_eq!(got.status, 200, "{path}: {}", got.body);
        assert_eq!(got.json()["ok"], true);
    }
    assert!(overrides_file(&s).is_file());
    let named = |host: &str| {
        let full = amend(
            &credentials(&s),
            "Host",
            Some(&format!("{host}:{}", s.port)),
        );
        amend(&full, "Origin", Some(&format!("http://{host}:{}", s.port)))
    };
    for host in ["localhost", "LOCALHOST", "127.0.0.1"] {
        let got = send(s.port, "POST", "/api/refresh", &named(host), "");
        assert_eq!(got.status, 200, "{host}: {}", got.body);
    }
}

#[test]
fn a_get_with_a_foreign_host_gets_403() {
    let h = world("tsec-host");
    let s = serve(&h);
    let port = s.port;
    let hosts = [
        format!("evil.example:{port}"),
        format!("127.0.0.1.evil.example:{port}"),
        "127.0.0.1:1".to_string(),
        "127.0.0.1".to_string(),
    ];
    let paths = [
        "/",
        "/assets/app.js",
        "/api/snapshot",
        "/api/stream",
        "/api/series",
        "/api/journal",
        "/api/journal?date=2026-09-28",
        "/api/skill-graph/summary",
        "/api/skill-graph/teammate/rust-developer",
        "/api/skill-graph/skill/tdd",
        "/api/skill-graph/gaps",
    ];
    for host in &hosts {
        for path in paths {
            let headers = amend(&local(&s), "Host", Some(host));
            let got = send(s.port, "GET", path, &headers, "");
            assert_forbidden(&got, &format!("{path} for host {host}"));
        }
    }
    for host in [format!("localhost:{port}"), format!("LocalHost:{port}")] {
        let headers = amend(&local(&s), "Host", Some(&host));
        assert_eq!(send(s.port, "GET", "/", &headers, "").status, 200, "{host}");
    }
}

#[test]
fn a_body_over_64_kib_gets_413_and_one_of_64_kib_is_read() {
    let h = world("tsec-413");
    let s = serve(&h);
    for path in POSTS {
        let big = "x".repeat(LIMIT + 1);
        let got = send(s.port, "POST", path, &credentials(&s), &big);
        assert_eq!(got.status, 413, "{path}: {}", got.body);
        assert!(got.json()["error"].is_string());
    }
    let edge = " ".repeat(LIMIT);
    let got = send(s.port, "POST", "/api/refresh", &credentials(&s), &edge);
    assert_eq!(got.status, 200, "{}", got.body);
    assert!(!overrides_file(&s).exists());
}

#[test]
fn a_path_with_dot_dot_gets_404_and_a_real_asset_gets_200() {
    let h = world("tsec-dots");
    let s = serve(&h);
    let paths = [
        "/assets/../app.js",
        "/assets/views/../app.js",
        "/assets/..%2fapp.js",
        "/assets/%2e%2e/app.js",
        "/assets/%2e%2e%2f%2e%2e%2fCargo.toml",
        "/assets/../../../../etc/passwd",
        "/assets//etc/passwd",
        "/assets/",
        "/assets/missing.js",
    ];
    for path in paths {
        let got = get(&s, path);
        assert_eq!(got.status, 404, "{path}: {}", got.body);
        assert!(!got.body.contains("root:"), "{path}");
    }
    assert_eq!(get(&s, "/assets/app.js").status, 200);
    assert_eq!(get(&s, "/assets/views/overview.js").status, 200);
}

fn every_kind_of_response(s: &Served) -> Vec<(String, Resp)> {
    let cross = amend(&local(s), "Origin", Some("http://evil.example"));
    let preflight = amend(&cross, "Access-Control-Request-Method", Some("POST"));
    let mut out = vec![
        ("the page".to_string(), get(s, "/")),
        ("an asset".to_string(), get(s, "/assets/app.js")),
        ("a json answer".to_string(), get(s, "/api/snapshot")),
        ("a 400".to_string(), get(s, "/api/series?metric=joules")),
        ("a 404".to_string(), get(s, "/api/nothing")),
        (
            "a cross origin read".to_string(),
            send(s.port, "GET", "/api/snapshot", &cross, ""),
        ),
        (
            "a preflight".to_string(),
            send(s.port, "OPTIONS", "/api/refresh", &preflight, ""),
        ),
        (
            "a 403".to_string(),
            send(s.port, "POST", "/api/refresh", &local(s), ""),
        ),
        (
            "a 200 post".to_string(),
            send(s.port, "POST", "/api/refresh", &credentials(s), ""),
        ),
    ];
    let big = "x".repeat(LIMIT + 1);
    out.push((
        "a 413".to_string(),
        send(s.port, "POST", "/api/refresh", &credentials(s), &big),
    ));
    out
}

#[test]
fn no_response_carries_a_cors_header_and_every_one_has_the_security_headers() {
    let h = world("tsec-headers");
    let s = serve(&h);
    for (what, got) in every_kind_of_response(&s) {
        assert!(got.status >= 200, "{what}: {}", got.head);
        for name in got.field_names() {
            assert!(!name.starts_with("access-control-"), "{what}: {name}");
        }
        let nosniff = got.header("x-content-type-options");
        assert_eq!(nosniff.as_deref(), Some("nosniff"), "{what}: {}", got.head);
        let cache = got.header("cache-control");
        assert_eq!(cache.as_deref(), Some("no-store"), "{what}: {}", got.head);
    }
}

#[test]
fn the_page_has_a_strict_csp_and_the_stream_has_no_cors_header() {
    let h = world("tsec-csp");
    let s = serve(&h);
    let page = get(&s, "/");
    let csp = page.header("content-security-policy").expect("a CSP");
    for banned in ["unsafe-inline", "unsafe-eval", "*"] {
        assert!(!csp.contains(banned), "{banned} in {csp}");
    }
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert!(!page.body.contains(&s.token));
    assert!(get(&s, "/api/snapshot")
        .header("content-security-policy")
        .is_none());

    let mut tcp = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let raw = format!(
        "GET /api/stream HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://evil.example\r\n\r\n",
        s.port
    );
    tcp.write_all(raw.as_bytes()).unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        tcp.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    let stream = parse(&String::from_utf8_lossy(&head));
    assert_eq!(stream.status, 200, "{}", stream.head);
    assert_eq!(stream.header("cache-control").as_deref(), Some("no-cache"));
    assert!(stream
        .field_names()
        .iter()
        .all(|n| !n.starts_with("access-control-")));
}

fn listening(pid: u32) -> Vec<String> {
    let out = std::process::Command::new("lsof")
        .args([
            "-nP",
            "-a",
            "-iTCP",
            "-sTCP:LISTEN",
            "-Fn",
            "-p",
            &pid.to_string(),
        ])
        .output()
        .expect("running lsof");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix('n').map(str::to_string))
        .collect()
}

#[test]
fn the_server_files_are_private_and_the_listener_is_on_loopback_only() {
    let h = world("tsec-private");
    let s = serve(&h);
    let file = h.state.join("telemetry/server.json");
    let key = harness::page_key_socket(&h.state);
    for (path, want) in [
        (file.as_path(), 0o600),
        (&key, 0o600),
        (key.parent().unwrap(), 0o700),
    ] {
        let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, want, "{} is mode {mode:o}", path.display());
    }
    let token = &s.token;
    assert!(
        token.len() == 32 && token.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{token}"
    );
    let info = read_info(&h);
    assert_eq!(info["token"], Value::Null, "server.json holds a token");
    assert_eq!(info["host"], "127.0.0.1");
    assert_eq!(info["url"], format!("http://127.0.0.1:{}/", s.port));
    assert_eq!(info["pid"], s.collector.child.id());

    let sockets = listening(s.collector.child.id());
    assert_eq!(sockets, [format!("127.0.0.1:{}", s.port)], "{sockets:?}");
}

#[test]
fn a_new_collector_replaces_a_left_key_socket_and_skips_a_port_that_is_held() {
    let mut h = world("tsec-port");
    h.without("HORCH_TELEMETRY_PORT");
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap().port();
    let recorded = serde_json::json!({
        "schema": 1, "url": format!("http://127.0.0.1:{taken}/"), "host": "127.0.0.1",
        "port": taken, "pid": 1, "pid_start": null,
        "started_at": "2026-12-01T00:00:00Z",
    });
    std::fs::create_dir_all(h.state.join("telemetry")).unwrap();
    std::fs::write(h.state.join("telemetry/server.json"), recorded.to_string()).unwrap();
    let left = harness::page_key_socket(&h.state);
    std::fs::create_dir_all(left.parent().unwrap()).unwrap();
    drop(UnixListener::bind(&left).unwrap());
    let c = Collector::start(&h);
    let file = h.state.join("telemetry/server.json");
    let info: Value = harness::wait_for("a new server.json", || {
        let info: Value = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
        (info["port"] != taken).then_some(info)
    });
    let port = u16::try_from(info["port"].as_u64().unwrap()).unwrap();
    assert_eq!(harness::page_token(&h.state, port).len(), 32);
    let page = send(
        port,
        "GET",
        "/",
        &vec![field("Host", format!("127.0.0.1:{port}"))],
        "",
    );
    assert_eq!(page.status, 200);
    drop(c);
    drop(held);
}
