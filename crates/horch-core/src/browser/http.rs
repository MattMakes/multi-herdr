use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

pub fn get(port: u16, path: &str, timeout: Duration) -> Result<String> {
    let deadline = Instant::now() + timeout;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, timeout)?;
    stream.set_write_timeout(Some(timeout))?;
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes())?;
    let raw = read_response(&mut stream, deadline)?;
    let (_, body) = split(&raw).ok_or(ErrorKind::UnexpectedEof)?;
    String::from_utf8(body.to_vec()).map_err(|_| invalid("the body is not UTF-8"))
}

fn read_response(stream: &mut TcpStream, deadline: Instant) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    loop {
        let wanted = expected_len(&raw)?;
        if let Some(len) = wanted.filter(|len| raw.len() >= *len) {
            raw.truncate(len);
            return Ok(raw);
        }
        if raw.len() > RESPONSE_LIMIT {
            return Err(invalid("the response is too large"));
        }
        if !read_more(stream, &mut raw, deadline)? {
            return match wanted {
                Some(_) => Err(ErrorKind::UnexpectedEof.into()),
                None => Ok(raw),
            };
        }
    }
}

fn read_more(stream: &mut TcpStream, raw: &mut Vec<u8>, deadline: Instant) -> Result<bool> {
    let mut chunk = [0u8; 8192];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut chunk) {
            Ok(n) => {
                raw.extend(chunk.iter().take(n));
                return Ok(n > 0);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e),
        }
    }
}

fn split(raw: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    Some((raw.get(..end)?, raw.get(end + 4..)?))
}

fn expected_len(raw: &[u8]) -> Result<Option<usize>> {
    let Some((head, _)) = split(raw) else {
        return Ok(None);
    };
    let text = std::str::from_utf8(head).map_err(|_| invalid("the head is not UTF-8"))?;
    let mut lines = text.split("\r\n");
    let status = lines.next().unwrap_or_default();
    if !status.starts_with("HTTP/1.") || status.split(' ').nth(1) != Some("200") {
        return Err(invalid("the status is not 200"));
    }
    let mut length = None;
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(invalid("the response has a transfer encoding"));
        }
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(body_len(value)?);
        }
    }
    Ok(length.map(|body| head.len() + 4 + body))
}

fn body_len(value: &str) -> Result<usize> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|len| *len <= RESPONSE_LIMIT)
        .ok_or_else(|| invalid("the content length is not usable"))
}

fn invalid(why: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}
