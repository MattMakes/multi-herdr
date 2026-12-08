use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

const HEAD_LIMIT: u64 = 16 * 1024;
const HEADER_LIMIT: usize = 100;
const DRAIN_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Other,
}

pub type Headers = [(String, String)];

pub struct Conn {
    reader: BufReader<TcpStream>,
    open: bool,
    timeout: Duration,
    until: Instant,
}

struct Timed<'a> {
    reader: &'a mut BufReader<TcpStream>,
    until: Instant,
}

pub struct Request<'a> {
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    length: usize,
    unread: bool,
    conn: &'a mut Conn,
}

pub enum Next<'a> {
    Request(Request<'a>),
    Malformed,
    Closed,
}

pub enum BodyError {
    TooLarge,
    Unreadable,
}

struct Head {
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    keep: bool,
}

impl Conn {
    pub fn new(stream: TcpStream, timeout: Duration) -> Conn {
        let _ = stream.set_write_timeout(Some(timeout));
        Conn {
            reader: BufReader::new(stream),
            open: true,
            timeout,
            until: Instant::now() + timeout,
        }
    }

    pub fn open(&self) -> bool {
        self.open
    }

    pub fn next(&mut self) -> Next<'_> {
        self.until = Instant::now() + self.timeout;
        let head = match self.read_head() {
            Ok(Some(head)) => head,
            Ok(None) => return Next::Closed,
            Err(_) => return Next::Malformed,
        };
        let Some(length) = body_length(&head.headers) else {
            return Next::Malformed;
        };
        self.open = head.keep;
        Next::Request(Request {
            method: head.method,
            url: head.url,
            headers: head.headers,
            length,
            unread: length > 0,
            conn: self,
        })
    }

    pub fn refuse(&mut self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        self.open = false;
        let _ = write_reply(self.reader.get_mut(), status, headers, body, false);
        self.drain();
    }

    pub fn turn_away(&mut self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        self.open = false;
        let stream = self.reader.get_mut();
        let _ = write_reply(stream, status, headers, body, false);
        let _ = stream.shutdown(Shutdown::Write);
        let _ = stream.set_nonblocking(true);
        let _ = io::copy(&mut (&mut self.reader).take(DRAIN_LIMIT), &mut io::sink());
    }

    fn timed(&mut self) -> Timed<'_> {
        Timed {
            reader: &mut self.reader,
            until: self.until,
        }
    }

    fn drain(&mut self) {
        let _ = self.reader.get_ref().shutdown(Shutdown::Write);
        let _ = io::copy(&mut self.timed().take(DRAIN_LIMIT), &mut io::sink());
    }

    fn read_head(&mut self) -> io::Result<Option<Head>> {
        let mut timed = self.timed();
        if timed.fill_buf().map_or(true, <[u8]>::is_empty) {
            return Ok(None);
        }
        let mut limited = timed.take(HEAD_LIMIT);
        let first = read_line(&mut limited)?;
        let (method, url, keep) = request_line(&first)?;
        let headers = read_headers(&mut limited)?;
        let keep = keep && !wants_close(&headers);
        Ok(Some(Head {
            method,
            url,
            headers,
            keep,
        }))
    }
}

impl Request<'_> {
    pub fn method(&self) -> Method {
        self.method
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn headers(&self) -> &Headers {
        &self.headers
    }

    pub fn body(&mut self, limit: usize) -> Result<Vec<u8>, BodyError> {
        if self.length > limit {
            return Err(BodyError::TooLarge);
        }
        let mut body = vec![0u8; self.length];
        self.conn
            .timed()
            .read_exact(&mut body)
            .map_err(|_| BodyError::Unreadable)?;
        self.unread = false;
        Ok(body)
    }

    pub fn respond(self, status: u16, headers: &[(&str, &str)], body: &[u8]) {
        let conn = self.conn;
        conn.open &= !self.unread;
        let stream = conn.reader.get_mut();
        if write_reply(stream, status, headers, body, conn.open).is_err() {
            conn.open = false;
        }
        if self.unread {
            conn.drain();
        }
    }

    pub fn into_stream(self) -> io::Result<TcpStream> {
        self.conn.open = false;
        self.conn.reader.get_ref().try_clone()
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Timed<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.reader.buffer().is_empty() {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.reader.get_ref().set_read_timeout(Some(left))?;
        }
        self.reader.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.reader.consume(n);
    }
}

fn read_line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line)?;
    let Some(text) = line.strip_suffix(b"\r\n") else {
        return Err(invalid(
            "a line of the request head has no CRLF or is too long",
        ));
    };
    if text.iter().any(|&b| b.is_ascii_control() && b != b'\t') {
        return Err(invalid("the request head has a control byte"));
    }
    String::from_utf8(text.to_vec()).map_err(|_| invalid("the request head is not UTF-8"))
}

fn request_line(line: &str) -> io::Result<(Method, String, bool)> {
    let mut parts = line.split(' ');
    let (Some(method), Some(url), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid("a bad request line"));
    };
    let keep = match version {
        "HTTP/1.1" => true,
        "HTTP/1.0" => false,
        _ => return Err(invalid("an unsupported HTTP version")),
    };
    let method = match method {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => Method::Other,
    };
    Ok((method, url.to_string(), keep))
}

fn read_headers(reader: &mut impl BufRead) -> io::Result<Vec<(String, String)>> {
    let mut headers = Vec::new();
    loop {
        let line = read_line(reader)?;
        if line.is_empty() {
            return Ok(headers);
        }
        if headers.len() == HEADER_LIMIT {
            return Err(invalid("the request has more than 100 headers"));
        }
        headers.push(field(&line)?);
    }
}

fn field(line: &str) -> io::Result<(String, String)> {
    let (name, value) = line
        .split_once(':')
        .ok_or_else(|| invalid("a header line without a colon"))?;
    if name.is_empty() || !name.bytes().all(token_byte) {
        return Err(invalid("a header name that is not a token"));
    }
    Ok((name.to_string(), value.trim().to_string()))
}

fn token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

pub fn header<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(field, _)| field.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn wants_close(headers: &Headers) -> bool {
    header(headers, "Connection").is_some_and(|v| v.to_ascii_lowercase().contains("close"))
}

fn body_length(headers: &Headers) -> Option<usize> {
    if header(headers, "Transfer-Encoding").is_some() {
        return None;
    }
    let mut lengths = headers
        .iter()
        .filter(|(field, _)| field.eq_ignore_ascii_case("Content-Length"))
        .map(|(_, value)| value.as_str());
    let Some(first) = lengths.next() else {
        return Some(0);
    };
    if lengths.any(|other| other != first) {
        return None;
    }
    digits(first)
}

fn digits(value: &str) -> Option<usize> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

pub fn write_reply(
    out: &mut impl Write,
    status: u16,
    headers: &[(&str, &str)],
    body: &[u8],
    keep: bool,
) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (field, value) in headers {
        head.push_str(&format!("{field}: {value}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    if !keep {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())?;
    out.write_all(body)?;
    out.flush()
}
