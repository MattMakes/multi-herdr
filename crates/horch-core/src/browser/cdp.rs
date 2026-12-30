use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::DevTools;

const MESSAGE_LIMIT: usize = 8 * 1024 * 1024;
const HEAD_LIMIT: usize = 16 * 1024;
const REQUEST_ID: u64 = 1;
const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

pub(super) const FINAL: u8 = 0x80;
const CONTINUATION: u8 = 0x0;
pub(super) const TEXT: u8 = 0x1;
const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
const PONG: u8 = 0xA;

pub fn call(devtools: &DevTools, method: &str, timeout: Duration) -> Result<Value> {
    let mut socket = Socket::open(devtools, timeout)?;
    let request = json!({"id": REQUEST_ID, "method": method}).to_string();
    socket.send(request.as_bytes())?;
    loop {
        let message: Value = serde_json::from_slice(&socket.message()?)?;
        if message.get("id").and_then(Value::as_u64) == Some(REQUEST_ID) {
            let result = message.get("result").cloned();
            return result.ok_or_else(|| invalid("Chrome refused the command"));
        }
    }
}

pub(super) fn masked_frame(first: u8, body: &[u8]) -> Vec<u8> {
    let random = crate::random::bytes();
    let mask = &random[..4];
    let mut frame = vec![first];
    match u16::try_from(body.len()) {
        Ok(len @ 0..=125) => frame.push(0x80 | len.to_be_bytes()[1]),
        Ok(len) => {
            frame.push(0x80 | 126);
            frame.extend(len.to_be_bytes());
        }
        Err(_) => {
            frame.push(0x80 | 127);
            frame.extend((body.len() as u64).to_be_bytes());
        }
    }
    frame.extend(mask);
    frame.extend(body.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
    frame
}

struct Socket {
    stream: TcpStream,
    unread: Vec<u8>,
    deadline: Instant,
}

impl Socket {
    fn open(devtools: &DevTools, timeout: Duration) -> Result<Socket> {
        let deadline = Instant::now() + timeout;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, devtools.port));
        let mut stream = TcpStream::connect_timeout(&address, timeout)?;
        stream.set_write_timeout(Some(timeout))?;
        let DevTools { port, path } = devtools;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(request.as_bytes())?;
        let mut socket = Socket {
            stream,
            unread: Vec::new(),
            deadline,
        };
        let head = socket.head()?;
        match accepted(&head) {
            true => Ok(socket),
            false => Err(invalid("the server did not accept the WebSocket")),
        }
    }

    fn head(&mut self) -> Result<Vec<u8>> {
        loop {
            let end = self.unread.windows(4).position(|w| w == b"\r\n\r\n");
            if let Some(end) = end {
                return self.take(end + 4);
            }
            if self.unread.len() > HEAD_LIMIT {
                return Err(invalid("the head is too large"));
            }
            self.fill()?;
        }
    }

    fn fill(&mut self) -> Result<()> {
        let mut chunk = [0u8; 8192];
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    self.unread.extend(chunk.iter().take(n));
                    return Ok(());
                }
                Err(e) if is_retry(e.kind()) => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn take(&mut self, len: usize) -> Result<Vec<u8>> {
        while self.unread.len() < len {
            self.fill()?;
        }
        let rest = self.unread.split_off(len);
        Ok(std::mem::replace(&mut self.unread, rest))
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut array = [0; N];
        array.copy_from_slice(&self.take(N)?);
        Ok(array)
    }

    fn send(&mut self, body: &[u8]) -> Result<()> {
        self.stream.write_all(&masked_frame(FINAL | TEXT, body))
    }

    fn message(&mut self) -> Result<Vec<u8>> {
        let mut message: Option<Vec<u8>> = None;
        loop {
            let [first, second] = self.take_array()?;
            let len = self.frame_len(second)?;
            let body = self.take(len)?;
            match (first & 0x0F, &mut message) {
                (PING | PONG, _) => continue,
                (CLOSE, _) => return Err(ErrorKind::ConnectionAborted.into()),
                (TEXT, None) => message = Some(body),
                (CONTINUATION, Some(whole)) => whole.extend(body),
                _ => return Err(invalid("the frame is out of order")),
            }
            let size = message.as_ref().map_or(0, Vec::len);
            if size > MESSAGE_LIMIT {
                return Err(invalid("the message is too large"));
            }
            if first & 0x80 != 0 {
                return Ok(message.unwrap_or_default());
            }
        }
    }

    fn frame_len(&mut self, second: u8) -> Result<usize> {
        if second & 0x80 != 0 {
            return Err(invalid("a server frame is masked"));
        }
        let len = match second {
            126 => u64::from(u16::from_be_bytes(self.take_array()?)),
            127 => u64::from_be_bytes(self.take_array()?),
            short => u64::from(short),
        };
        usize::try_from(len)
            .ok()
            .filter(|len| *len <= MESSAGE_LIMIT)
            .ok_or_else(|| invalid("the frame is too large"))
    }
}

fn accepted(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let mut lines = text.split("\r\n");
    let switched = lines
        .next()
        .is_some_and(|status| status.starts_with("HTTP/1.1 101"));
    switched
        && lines
            .filter_map(|line| line.split_once(':'))
            .any(|(name, value)| {
                name.eq_ignore_ascii_case("sec-websocket-accept") && value.trim() == ACCEPT
            })
}

fn is_retry(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
    )
}

fn invalid(why: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}
