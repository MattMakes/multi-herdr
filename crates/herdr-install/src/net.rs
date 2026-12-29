use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};

pub const FETCH_TIMEOUT: Duration = Duration::from_secs(120);

const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

const MAX_TEXT_BYTES: u64 = 10 * 1024 * 1024;

const MAX_REDIRECTS: &str = "10";

const STATUS_DIGITS: usize = 3;

const CURL_HTTP_ERROR: i32 = 22;

const CURL_TOO_LARGE: i32 = 63;

#[derive(Debug)]
pub struct HttpStatus {
    pub url: String,
    pub status: u16,
}

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} answered HTTP {}", self.url, self.status)
    }
}

impl std::error::Error for HttpStatus {}

pub fn fetch_text(url: &str) -> Result<String> {
    let body = fetch(url, &[], FETCH_TIMEOUT, MAX_TEXT_BYTES)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub fn fetch(url: &str, headers: &[&str], timeout: Duration, max_bytes: u64) -> Result<Vec<u8>> {
    let arguments = curl_arguments(url, headers, timeout, max_bytes);
    fetch_with(&system_curl(), &arguments, url, max_bytes)
}

fn curl_arguments(url: &str, headers: &[&str], timeout: Duration, max_bytes: u64) -> Vec<OsString> {
    let first_protocol = if is_loopback_http(url) {
        "=http"
    } else {
        "=https"
    };
    let timeout = timeout.as_secs_f64().to_string();
    let max_bytes = max_bytes.to_string();
    let mut arguments = vec![
        "--disable",
        "--silent",
        "--show-error",
        "--globoff",
        "--proto",
        first_protocol,
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--fail",
        "--location",
        "--max-redirs",
        MAX_REDIRECTS,
        "--max-time",
        &timeout,
        "--max-filesize",
        &max_bytes,
        "--user-agent",
        USER_AGENT,
        "--write-out",
        "%{http_code}",
    ];
    for header in headers {
        arguments.extend(["--header", header]);
    }
    arguments.extend(["--", url]);
    arguments.into_iter().map(OsString::from).collect()
}

fn is_loopback_http(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let address = authority
        .parse::<SocketAddr>()
        .map(|socket| socket.ip())
        .or_else(|_| authority.parse::<IpAddr>());
    address.is_ok_and(|ip| ip.is_loopback())
}

fn system_curl() -> PathBuf {
    if cfg!(windows) {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        return Path::new(&windows).join("System32").join("curl.exe");
    }
    let shipped = Path::new("/usr/bin/curl");
    if shipped.is_file() {
        shipped.to_path_buf()
    } else {
        PathBuf::from("curl")
    }
}

fn fetch_with(curl: &Path, arguments: &[OsString], url: &str, max_bytes: u64) -> Result<Vec<u8>> {
    let mut child = Command::new(curl)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| cannot_start(curl, error))
        .with_context(|| format!("cannot reach {url}"))?;
    let too_large = || anyhow!("the answer from {url} is larger than {max_bytes} bytes");

    let answer_limit = max_bytes + STATUS_DIGITS as u64;
    let mut body =
        read_up_to(&mut child, answer_limit).with_context(|| format!("reading {url}"))?;
    if body.len() as u64 > answer_limit {
        return Err(too_large());
    }
    let ended = child
        .wait_with_output()
        .with_context(|| format!("waiting for curl to fetch {url}"))?;
    let status = body.split_off(body.len().saturating_sub(STATUS_DIGITS));
    match ended.status.code() {
        Some(0) => Ok(body),
        Some(CURL_HTTP_ERROR) => Err(HttpStatus {
            url: url.to_string(),
            status: String::from_utf8_lossy(&status)
                .parse()
                .with_context(|| format!("reading the HTTP status of {url}"))?,
        }
        .into()),
        Some(CURL_TOO_LARGE) => Err(too_large()),
        _ => bail!(
            "cannot reach {url}: {} ({})",
            String::from_utf8_lossy(&ended.stderr).trim(),
            ended.status
        ),
    }
}

fn read_up_to(child: &mut Child, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let stdout = child.stdout.take().context("curl has no output pipe")?;
    let read = stdout.take(limit + 1).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit {
        child.kill().context("stopping curl")?;
        child.wait().context("stopping curl")?;
    }
    read?;
    Ok(bytes)
}

fn cannot_start(curl: &Path, error: std::io::Error) -> anyhow::Error {
    if error.kind() != ErrorKind::NotFound {
        return anyhow!(error).context(format!("cannot run {}", curl.display()));
    }
    let remedy = if cfg!(windows) {
        "Windows 10 version 1803 and newer ship it, so update Windows"
    } else {
        "install it with the package manager of your system, for example `apt install curl`"
    };
    anyhow!("{} is missing: {remedy}", curl.display())
}

#[cfg(test)]
pub mod fixture {
    use super::USER_AGENT;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread::JoinHandle;

    pub fn serve_once(body: &'static [u8]) -> (String, JoinHandle<String>) {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        serve(move |stream| {
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        })
    }

    pub fn serve(
        answer: impl FnOnce(&mut TcpStream) + Send + 'static,
    ) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_head(&mut stream);
            answer(&mut stream);
            request
        });
        (url, server)
    }

    fn read_head(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "the client closed before the request head ended");
            request.extend_from_slice(&chunk[..n]);
        }
        String::from_utf8(request).unwrap().to_ascii_lowercase()
    }

    pub fn assert_user_agent(request: &str) {
        let expected = format!("user-agent: {}", USER_AGENT.to_ascii_lowercase());
        assert!(request.contains(&expected), "{request}");
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{assert_user_agent, serve, serve_once};
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    const ENOUGH_TIME: Duration = Duration::from_secs(60);

    fn failure(url: &str, timeout: Duration, max_bytes: u64) -> String {
        format!("{:#}", fetch(url, &[], timeout, max_bytes).unwrap_err())
    }

    #[test]
    fn fetch_text_sends_the_crate_user_agent() {
        let (url, server) = serve_once(b"ok");
        assert_eq!(fetch_text(&url).unwrap(), "ok");
        assert_user_agent(&server.join().unwrap());
    }

    #[test]
    fn fetch_sends_each_header_and_returns_the_bytes_as_sent() {
        let (url, server) = serve_once(&[0x1f, 0x8b, 0, 0xff]);
        let headers = ["Accept: application/json", "Accept-Encoding: gzip"];
        let body = fetch(&url, &headers, ENOUGH_TIME, 4).unwrap();
        assert_eq!(body, [0x1f, 0x8b, 0, 0xff]);
        let request = server.join().unwrap();
        assert!(
            request.contains("accept: application/json\r\n"),
            "{request}"
        );
        assert!(request.contains("accept-encoding: gzip\r\n"), "{request}");
    }

    #[test]
    fn an_http_error_keeps_its_status_and_names_the_url() {
        let (url, _server) = serve(|stream| {
            let answer = b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n{}";
            stream.write_all(answer).unwrap();
        });
        let error = fetch(&url, &[], ENOUGH_TIME, 100).unwrap_err();
        assert_eq!(error.downcast_ref::<HttpStatus>().unwrap().status, 404);
        assert_eq!(error.to_string(), format!("{url} answered HTTP 404"));
    }

    #[test]
    fn fetch_gives_up_at_the_timeout() {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let (url, _server) = serve(move |_| {
            let _ = stopped.recv();
        });
        let error = failure(&url, Duration::from_secs(1), 100);
        assert!(error.contains(&url) && error.contains("(28)"), "{error}");
        drop(stop);
    }

    #[cfg(unix)]
    #[test]
    fn fetch_stops_a_curl_that_passes_the_limit_and_then_stalls() {
        let stalled = ["-c", "head -c 20000 /dev/zero; exec sleep 60"].map(OsString::from);
        let started = std::time::Instant::now();
        let error = fetch_with(Path::new("/bin/sh"), &stalled, "https://x/a", 10_000).unwrap_err();
        assert!(started.elapsed() < ENOUGH_TIME / 2, "curl was not stopped");
        assert_eq!(
            error.to_string(),
            "the answer from https://x/a is larger than 10000 bytes"
        );
    }

    #[test]
    fn fetch_refuses_a_stated_length_over_the_limit() {
        let (url, _server) = serve_once(b"12345");
        let error = failure(&url, ENOUGH_TIME, 4);
        assert!(error.contains("larger than 4 bytes"), "{error}");
    }

    #[test]
    fn fetch_does_not_follow_a_redirect_to_http() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let location = format!("http://{}/b", target.local_addr().unwrap());
        let (url, _server) = serve(move |stream| {
            let answer =
                format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n");
            stream.write_all(answer.as_bytes()).unwrap();
        });
        let error = failure(&url, ENOUGH_TIME, 100);
        assert!(error.contains("(1)"), "{error}");
        assert_eq!(target.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    }

    #[test]
    fn only_a_loopback_address_may_use_http() {
        for url in [
            "http://127.0.0.1:8/a",
            "http://127.0.0.1",
            "http://[::1]:8/a",
        ] {
            assert!(is_loopback_http(url), "{url}");
        }
        for url in [
            "http://192.0.2.1/a",
            "http://localhost/a",
            "http://127.0.0.1@example.invalid/a",
            "http://127.0.0.1:8@example.invalid/a",
            "http://127.0.0.1:8\\@example.invalid/a",
            "http://127.0.0.1.example.invalid/a",
            "file:///etc/hosts",
        ] {
            assert!(!is_loopback_http(url), "{url}");
            let error = failure(url, ENOUGH_TIME, 1_000_000);
            assert!(error.contains("(1)"), "{url}: {error}");
        }
    }

    #[test]
    fn a_url_that_looks_like_an_option_is_not_an_option() {
        assert!(fetch("--version", &[], ENOUGH_TIME, 1_000_000).is_err());
    }

    #[test]
    fn a_missing_curl_says_how_to_get_it() {
        let absent = Path::new("/nonexistent/curl");
        let error = fetch_with(absent, &[], "https://x/a", 1).unwrap_err();
        let error = format!("{error:#}");
        assert!(error.contains("https://x/a"), "{error}");
        assert!(error.contains("/nonexistent/curl is missing: "), "{error}");
    }
}
