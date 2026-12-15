use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

use super::*;

const GUARD: Duration = Duration::from_secs(5);

fn open(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(GUARD)).unwrap();
    stream
}

fn finish(mut stream: TcpStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    match stream.read_to_end(&mut bytes) {
        Ok(_) => bytes,
        Err(e) if e.kind() == ErrorKind::ConnectionReset => bytes,
        Err(e) => panic!("the server did not close the connection: {e}"),
    }
}

fn exchange(port: u16, raw: &[u8]) -> Vec<u16> {
    let mut stream = open(port);
    stream.write_all(raw).unwrap();
    statuses(&finish(stream))
}

fn statuses(mut rest: &[u8]) -> Vec<u16> {
    let mut out = Vec::new();
    while let Some(end) = find(rest, b"\r\n\r\n") {
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        let got = Got {
            status: head
                .split(' ')
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            head,
            body: String::new(),
        };
        let length: usize = got
            .header("Content-Length")
            .map_or(0, |n| n.parse().unwrap());
        out.push(got.status);
        rest = &rest[(end + 4 + length).min(rest.len())..];
    }
    out
}

fn host(f: &Fixture) -> String {
    format!("Host: 127.0.0.1:{}\r\n", f.info.port)
}

fn with_head(f: &Fixture, lines: &str) -> Vec<u16> {
    let raw = format!("GET /api/snapshot HTTP/1.1\r\n{}{lines}\r\n", host(f));
    exchange(f.info.port, raw.as_bytes())
}

fn post_length(f: &Fixture, lengths: &[&str], body: &str) -> Vec<u16> {
    let port = f.info.port;
    let mut raw = format!(
        "POST /api/unknown HTTP/1.1\r\n{}Origin: http://127.0.0.1:{port}\r\n\
         X-Horch-Token: {}\r\nConnection: close\r\n",
        host(f),
        f.info.token
    );
    for length in lengths {
        raw.push_str(&format!("Content-Length: {length}\r\n"));
    }
    raw.push_str("\r\n");
    raw.push_str(body);
    exchange(port, raw.as_bytes())
}

#[test]
fn a_request_line_over_the_limit_gets_400() {
    let f = serve();
    let path = format!("/{}", "a".repeat(17 * 1024));
    let raw = format!("GET {path} HTTP/1.1\r\n{}\r\n", host(&f));
    assert_eq!(exchange(f.info.port, raw.as_bytes()), [400]);
}

#[test]
fn a_header_block_over_the_limit_gets_400() {
    let f = serve();
    let big = format!("X-Big: {}\r\n", "b".repeat(1000)).repeat(20);
    assert_eq!(with_head(&f, &big), [400]);
}

#[test]
fn more_than_100_headers_get_400() {
    let f = serve();
    let fields = |n: usize| (0..n).map(|i| format!("X-{i}: 1\r\n")).collect::<String>();
    assert_eq!(
        with_head(&f, &format!("Connection: close\r\n{}", fields(98))),
        [200]
    );
    assert_eq!(
        with_head(&f, &format!("Connection: close\r\n{}", fields(99))),
        [400]
    );
}

fn trickle(stream: TcpStream, raw: &'static [u8]) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut stream = stream;
        for byte in raw {
            if stream.write_all(std::slice::from_ref(byte)).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    })
}

#[test]
fn a_slow_client_is_closed_and_other_clients_get_replies() {
    let f = serve_with(Duration::from_millis(500));
    let slow = open(f.info.port);
    let writer = trickle(
        slow.try_clone().unwrap(),
        b"GET /api/snapshot HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    assert_eq!(get(&f, "/api/snapshot").status, 200);
    let bytes = finish(slow);
    assert!(
        bytes.is_empty() || bytes.starts_with(b"HTTP/1.1 400"),
        "{bytes:?}"
    );
    writer.join().unwrap();
}

#[test]
fn a_body_longer_than_its_length_is_read_as_the_next_request() {
    let f = serve();
    let port = f.info.port;
    let raw = format!(
        "POST /api/unknown HTTP/1.1\r\n{}Origin: http://127.0.0.1:{port}\r\n\
         X-Horch-Token: {}\r\nContent-Length: 2\r\n\r\n{{}}smuggled",
        host(&f),
        f.info.token
    );
    let mut stream = open(port);
    stream.write_all(raw.as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    assert_eq!(statuses(&finish(stream)), [404, 400]);
}

#[test]
fn two_different_content_lengths_get_400() {
    let f = serve();
    assert_eq!(post_length(&f, &["2", "3"], "{}x"), [400]);
    assert_eq!(post_length(&f, &["2", "2"], "{}"), [404]);
}

#[test]
fn a_content_length_that_is_not_only_digits_gets_400() {
    let f = serve();
    for length in [
        "+2",
        "-2",
        "2 2",
        "2\t2",
        "2a",
        "0x2",
        "",
        "99999999999999999999999",
    ] {
        assert_eq!(post_length(&f, &[length], "{}"), [400], "{length:?}");
    }
    assert_eq!(post_length(&f, &[" 2 "], "{}"), [404]);
}

#[test]
fn transfer_encoding_with_or_without_content_length_gets_400() {
    let f = serve();
    let chunked = "Transfer-Encoding: chunked\r\n";
    assert_eq!(with_head(&f, chunked), [400]);
    assert_eq!(
        with_head(&f, &format!("{chunked}Content-Length: 0\r\n")),
        [400]
    );
}

#[test]
fn a_bare_lf_line_end_gets_400() {
    let f = serve();
    let port = f.info.port;
    let bare = format!("GET / HTTP/1.1\nHost: 127.0.0.1:{port}\n\n");
    assert_eq!(exchange(port, bare.as_bytes()), [400]);
    let mixed = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\nX: 1\r\n\r\n");
    assert_eq!(exchange(port, mixed.as_bytes()), [400]);
}

#[test]
fn a_control_byte_in_a_header_gets_400() {
    let f = serve();
    for line in [
        "X-A: a\0b\r\n",
        "X-A: a\x01b\r\n",
        "X-A: a\rb\r\n",
        "X-A: a\x7fb\r\n",
        "X\0A: 1\r\n",
    ] {
        assert_eq!(with_head(&f, line), [400], "{line:?}");
    }
    assert_eq!(with_head(&f, "Host : evil.example\r\n"), [400]);
    assert_eq!(with_head(&f, "X-A: a\tb\r\nConnection: close\r\n"), [200]);
}

#[test]
fn an_http_1_0_request_is_served_and_closed() {
    let f = serve();
    let raw = format!("GET /api/snapshot HTTP/1.0\r\n{}\r\n", host(&f));
    let mut stream = open(f.info.port);
    stream.write_all(raw.as_bytes()).unwrap();
    let bytes = finish(stream);
    assert_eq!(statuses(&bytes), [200]);
    let head = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    assert!(head.contains("connection: close"), "{head}");
}

#[test]
fn a_request_with_no_host_gets_403() {
    let f = serve();
    let port = f.info.port;
    for version in ["HTTP/1.1", "HTTP/1.0"] {
        let raw = format!("GET / {version}\r\nConnection: close\r\n\r\n");
        assert_eq!(exchange(port, raw.as_bytes()), [403], "{version}");
    }
}

#[test]
fn a_forged_host_gets_403() {
    let f = serve();
    let port = f.info.port;
    let good = format!("127.0.0.1:{port}");
    let hosts = [
        format!("Host: {good}\r\nHost: evil.example:{port}\r\n"),
        format!("Host: evil.example:{port}\r\nHost: {good}\r\n"),
        format!("Host: {good}\r\nHost: {good}\r\n"),
        format!("Host: 127.0.0.1:{port}.evil.example\r\n"),
        format!("Host: evil.example@127.0.0.1:{port}\r\n"),
        format!("Host: 127.0.0.1:0{port}\r\n"),
        format!("Host: [::1]:{port}\r\n"),
        "Host: \r\n".to_string(),
    ];
    for lines in hosts {
        let raw = format!("GET / HTTP/1.1\r\n{lines}Connection: close\r\n\r\n");
        assert_eq!(exchange(port, raw.as_bytes()), [403], "{lines:?}");
    }
}

#[test]
fn a_forged_origin_gets_403() {
    let f = serve();
    let port = f.info.port;
    let good = format!("http://127.0.0.1:{port}");
    let origins = [
        vec![good.clone(), "http://evil.example".to_string()],
        vec!["http://evil.example".to_string(), good.clone()],
        vec![format!("{good}/")],
        vec![format!("http://127.0.0.1:{port}.evil.example")],
        vec![format!("http://evil.example@127.0.0.1:{port}")],
        vec![format!("HTTP://127.0.0.1:{port}x")],
    ];
    for values in origins {
        let mut headers = vec![("X-Horch-Token", f.info.token.clone())];
        headers.extend(values.iter().map(|v| ("Origin", v.clone())));
        let got = post_with(&f, "/api/unknown", &headers, "{}");
        assert_eq!(got.status, 403, "{values:?}");
    }
    let local = vec![
        ("Origin", format!("http://localhost:{port}")),
        ("X-Horch-Token", f.info.token.clone()),
    ];
    assert_eq!(post_with(&f, "/api/unknown", &local, "{}").status, 404);
}

fn a_reply(stream: &mut TcpStream, port: u16) -> u16 {
    let raw = format!("GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    if stream.write_all(raw.as_bytes()).is_err() {
        return 0;
    }
    read_kept_reply(stream).unwrap_or(0)
}

fn served_after_a_slot_frees(port: u16) -> bool {
    let deadline = Instant::now() + GUARD;
    while Instant::now() < deadline {
        let mut stream = open(port);
        if a_reply(&mut stream, port) == 200 {
            return true;
        }
    }
    false
}

#[test]
fn the_65th_connection_gets_503_and_does_not_block_the_next() {
    let f = serve();
    let port = f.info.port;
    let mut held: Vec<TcpStream> = (0..CONNECTIONS).map(|_| open(port)).collect();
    assert_eq!(a_reply(&mut held[0], port), 200);
    let _silent = open(port);
    assert_eq!(statuses(&finish(open(port))), [503]);
    assert_eq!(a_reply(&mut held[CONNECTIONS - 1], port), 200);
    held.pop();
    assert!(served_after_a_slot_frees(port));
}

#[test]
fn a_client_that_closes_during_a_reply_does_not_stop_the_server() {
    let f = serve();
    let port = f.info.port;
    for _ in 0..4 {
        let mut stream = open(port);
        let raw = format!("GET /assets/app.js HTTP/1.1\r\n{}\r\n", host(&f)).repeat(64);
        stream.write_all(raw.as_bytes()).unwrap();
        let mut some = [0u8; 16];
        stream.read_exact(&mut some).unwrap();
        drop(stream);
    }
    assert_eq!(get(&f, "/assets/app.js").status, 200);
    let mut kept = open(port);
    assert_eq!(a_reply(&mut kept, port), 200);
}

#[test]
fn a_pipelined_second_request_gets_its_own_reply() {
    let f = serve();
    let port = f.info.port;
    let first = format!("GET /api/snapshot HTTP/1.1\r\n{}\r\n", host(&f));
    let second = format!(
        "GET /nope HTTP/1.1\r\n{}Connection: close\r\n\r\n",
        host(&f)
    );
    assert_eq!(
        exchange(port, format!("{first}{second}").as_bytes()),
        [200, 404]
    );
    let post = format!(
        "POST /api/unknown HTTP/1.1\r\n{}Origin: http://127.0.0.1:{port}\r\n\
         X-Horch-Token: {}\r\nContent-Length: 2\r\n\r\n{{}}",
        host(&f),
        f.info.token
    );
    assert_eq!(
        exchange(port, format!("{post}{second}").as_bytes()),
        [404, 404]
    );
}
