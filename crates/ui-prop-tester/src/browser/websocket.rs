use std::hash::{BuildHasher, RandomState};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const MESSAGE_LIMIT: usize = 512 << 20;
const HEAD_LIMIT: usize = 16 << 10;
const CONTROL_LIMIT: usize = 125;
const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

const FINAL: u8 = 0x80;
const RESERVED: u8 = 0x70;
const MASKED: u8 = 0x80;

const CONTINUATION: u8 = 0x0;
const TEXT: u8 = 0x1;
const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
const PONG: u8 = 0xA;

pub struct WebSocket {
    stream: TcpStream,
    unread: Vec<u8>,
    fragments: Option<Vec<u8>>,
}

impl WebSocket {
    pub fn connect(url: &str, timeout: Duration) -> std::result::Result<WebSocket, String> {
        let address = Address::parse(url)?;
        let stream = address.connect(url, timeout)?;
        WebSocket::open(stream, &address, timeout)
            .map_err(|error| format!("cannot open the debugging socket {url}: {error}"))
    }

    pub fn send(&mut self, text: &str) -> Result<()> {
        self.write_frame(TEXT, text.as_bytes())
    }

    pub fn close(&mut self) -> Result<()> {
        self.write_frame(CLOSE, &[])
    }

    pub fn read(&mut self, wait: Duration) -> Result<Option<String>> {
        let _ = self.stream.set_read_timeout(Some(wait));
        loop {
            let Frame { head, body } = self.next_frame()?;
            match head.opcode {
                PING => self.write_frame(PONG, &body)?,
                PONG => {}
                CLOSE => {
                    let _ = self.write_frame(CLOSE, &body);
                    return Ok(None);
                }
                _ => {
                    let mut message = self.fragments.take().unwrap_or_default();
                    message.extend(body);
                    if head.is_final {
                        let text = String::from_utf8(message);
                        return text.map(Some).map_err(|_| invalid("a text is not UTF-8"));
                    }
                    self.fragments = Some(message);
                }
            }
        }
    }

    fn open(stream: TcpStream, address: &Address, timeout: Duration) -> Result<WebSocket> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        let mut socket = WebSocket {
            stream,
            unread: Vec::new(),
            fragments: None,
        };
        let Address { authority, path } = address;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        socket.stream.write_all(request.as_bytes())?;
        if !is_accepted(&socket.response_head()?) {
            return Err(invalid("the server did not accept the WebSocket"));
        }
        Ok(socket)
    }

    fn response_head(&mut self) -> Result<Vec<u8>> {
        loop {
            let end = self.unread.windows(4).position(|w| w == b"\r\n\r\n");
            if let Some(end) = end {
                return Ok(self.unread.drain(..end + 4).collect());
            }
            if self.unread.len() > HEAD_LIMIT {
                return Err(invalid("the response head is too large"));
            }
            self.fill()?;
        }
    }

    fn next_frame(&mut self) -> Result<Frame> {
        loop {
            if let Some(head) = FrameHead::parse(&self.unread)? {
                head.check(self.fragments.as_deref())?;
                let end = head.size + head.body_size;
                if self.unread.len() >= end {
                    let rest = self.unread.split_off(end);
                    let mut body = std::mem::replace(&mut self.unread, rest);
                    body.drain(..head.size);
                    return Ok(Frame { head, body });
                }
            }
            self.fill()?;
        }
    }

    fn fill(&mut self) -> Result<()> {
        let mut chunk = [0; 16 << 10];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    let why = "the peer ended the connection without a close frame";
                    return Err(Error::new(ErrorKind::UnexpectedEof, why));
                }
                Ok(size) => {
                    self.unread.extend_from_slice(&chunk[..size]);
                    return Ok(());
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn write_frame(&mut self, opcode: u8, body: &[u8]) -> Result<()> {
        let mut frame = Vec::with_capacity(body.len() + 14);
        frame.push(FINAL | opcode);
        match body.len() {
            size @ 0..=125 => frame.push(MASKED | size as u8),
            size @ 126..=0xFFFF => {
                frame.push(MASKED | 126);
                frame.extend((size as u16).to_be_bytes());
            }
            size => {
                frame.push(MASKED | 127);
                frame.extend((size as u64).to_be_bytes());
            }
        }
        let mask = random_mask();
        frame.extend(mask);
        frame.extend(body.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        self.stream.write_all(&frame)
    }
}

struct Address {
    authority: String,
    path: String,
}

impl Address {
    fn parse(url: &str) -> std::result::Result<Address, String> {
        let rest = url
            .strip_prefix("ws://")
            .filter(|rest| rest.bytes().all(|byte| byte.is_ascii_graphic()))
            .ok_or_else(|| format!("{url} is not a ws:// debugging address"))?;
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        if authority.is_empty() {
            return Err(format!("{url} has no host"));
        }
        Ok(Address {
            authority: authority.to_string(),
            path: format!("/{path}"),
        })
    }

    fn connect(&self, url: &str, timeout: Duration) -> std::result::Result<TcpStream, String> {
        let address = self.with_port();
        let resolved = address
            .to_socket_addrs()
            .map_err(|error| format!("cannot resolve {address}: {error}"))?
            .next()
            .ok_or_else(|| format!("cannot resolve {address}"))?;
        TcpStream::connect_timeout(&resolved, timeout)
            .map_err(|error| format!("cannot connect to {url}: {error}"))
    }

    fn with_port(&self) -> String {
        let authority = &self.authority;
        if authority.contains(':') && !authority.ends_with(']') {
            authority.clone()
        } else {
            format!("{authority}:80")
        }
    }
}

struct Frame {
    head: FrameHead,
    body: Vec<u8>,
}

struct FrameHead {
    is_final: bool,
    opcode: u8,
    size: usize,
    body_size: usize,
}

impl FrameHead {
    fn parse(bytes: &[u8]) -> Result<Option<FrameHead>> {
        let [first, second, rest @ ..] = bytes else {
            return Ok(None);
        };
        if first & RESERVED != 0 {
            return Err(invalid("a frame uses a reserved bit"));
        }
        if second & MASKED != 0 {
            return Err(invalid("a server frame is masked"));
        }
        let (size, body_size) = match second {
            126 => (4, rest.first_chunk().map(|b| u16::from_be_bytes(*b).into())),
            127 => (10, rest.first_chunk().map(|b| u64::from_be_bytes(*b))),
            short => (2, Some(u64::from(*short))),
        };
        let Some(body_size) = body_size else {
            return Ok(None);
        };
        Ok(Some(FrameHead {
            is_final: first & FINAL != 0,
            opcode: first & 0x0F,
            size,
            body_size: usize::try_from(body_size).unwrap_or(usize::MAX),
        }))
    }

    fn check(&self, fragments: Option<&[u8]>) -> Result<()> {
        match (self.opcode, fragments) {
            (PING | PONG | CLOSE, _) => {
                if !self.is_final || self.body_size > CONTROL_LIMIT {
                    return Err(invalid("a control frame is too large or in fragments"));
                }
            }
            (TEXT, None) | (CONTINUATION, Some(_)) => {
                let room = MESSAGE_LIMIT - fragments.map_or(0, <[u8]>::len);
                if self.body_size > room {
                    return Err(invalid("the message is too large"));
                }
            }
            (TEXT | CONTINUATION, _) => return Err(invalid("a frame is out of order")),
            _ => return Err(invalid("a frame is not text")),
        }
        Ok(())
    }
}

fn is_accepted(head: &[u8]) -> bool {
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

fn random_mask() -> [u8; 4] {
    let [a, b, c, d, ..] = RandomState::new().hash_one(()).to_ne_bytes();
    [a, b, c, d]
}

fn invalid(why: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    const LONG: Duration = Duration::from_secs(30);
    const SHORT: Duration = Duration::from_millis(1);

    fn answer(accept: &str) -> String {
        format!("HTTP/1.1 101 Switching Protocols\r\nsec-websocket-accept: {accept}\r\n\r\n")
    }

    fn connect_to(answer: Vec<u8>) -> (std::result::Result<WebSocket, String>, TcpStream, String) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the peer");
        let address = listener.local_addr().expect("the address of the peer");
        let peer = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept the client");
            stream.set_read_timeout(Some(LONG)).expect("a read timeout");
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.extend(read_bytes(&mut stream, 1));
            }
            stream.write_all(&answer).expect("answer the client");
            let request = String::from_utf8(request).expect("a request in UTF-8");
            (stream, request)
        });
        let client = WebSocket::connect(&format!("ws://{address}/devtools/x"), LONG);
        let (stream, request) = peer.join().expect("the peer answered");
        (client, stream, request)
    }

    fn connected() -> (WebSocket, TcpStream) {
        let (client, peer, _) = connect_to(answer(ACCEPT).into_bytes());
        (client.expect("an open socket"), peer)
    }

    fn read_bytes(stream: &mut TcpStream, size: usize) -> Vec<u8> {
        let mut bytes = vec![0; size];
        stream.read_exact(&mut bytes).expect("bytes of the client");
        bytes
    }

    fn read_masked_body(peer: &mut TcpStream, size: usize) -> Vec<u8> {
        let mask = read_bytes(peer, 4);
        let body = read_bytes(peer, size);
        body.iter()
            .zip(mask.iter().cycle())
            .map(|(b, m)| b ^ m)
            .collect()
    }

    fn write(peer: &mut TcpStream, bytes: &[u8]) {
        peer.write_all(bytes).expect("write to the client");
    }

    fn assert_times_out(client: &mut WebSocket) {
        let error = client.read(SHORT).expect_err("a frame is not complete");
        assert!(
            matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "{error:?}"
        );
    }

    fn refusal(frames: &[u8]) -> Error {
        let (mut client, mut peer) = connected();
        write(&mut peer, frames);
        client.read(LONG).expect_err("the client refuses the frame")
    }

    #[test]
    fn the_request_names_the_host_the_path_and_the_upgrade() {
        let (client, peer, request) = connect_to(answer(ACCEPT).into_bytes());
        client.expect("an open socket");
        let host = peer.local_addr().expect("the address of the peer");
        let lines: Vec<&str> = request.split("\r\n").collect();
        assert_eq!(lines[0], "GET /devtools/x HTTP/1.1");
        for line in [
            format!("Host: {host}").as_str(),
            "Upgrade: websocket",
            "Connection: Upgrade",
            "Sec-WebSocket-Version: 13",
        ] {
            assert!(lines.contains(&line), "{line} is not in {request}");
        }
    }

    #[test]
    fn a_wrong_accept_key_or_status_is_refused() {
        let page = format!("HTTP/1.1 200 OK\r\nSec-WebSocket-Accept: {ACCEPT}\r\n\r\n");
        for answer in [answer("bm90IHRoZSBrZXk="), page] {
            let (client, _, _) = connect_to(answer.into_bytes());
            let error = client.err().expect("the client refuses the answer");
            assert!(error.contains("did not accept the WebSocket"), "{error}");
        }
    }

    #[test]
    fn a_url_without_a_ws_scheme_a_host_or_clean_text_is_refused() {
        for (url, why) in [
            ("http://localhost/", "is not a ws:// debugging address"),
            ("ws:///devtools", "has no host"),
            (
                "ws://localhost/a\r\nX: y",
                "is not a ws:// debugging address",
            ),
        ] {
            let error = WebSocket::connect(url, LONG).err().expect("a refusal");
            assert!(error.ends_with(why), "{error}");
        }
    }

    #[test]
    fn a_url_without_a_port_uses_port_80() {
        for (url, address) in [
            ("ws://localhost/x", "localhost:80"),
            ("ws://[::1]", "[::1]:80"),
            ("ws://[::1]:9222/x", "[::1]:9222"),
        ] {
            assert_eq!(Address::parse(url).expect(url).with_port(), address);
        }
    }

    #[test]
    fn a_frame_in_the_same_packet_as_the_handshake_is_read() {
        let mut bytes = answer(ACCEPT).into_bytes();
        bytes.extend(b"\x81\x02hi");
        let (client, _peer, _) = connect_to(bytes);
        let text = client.expect("an open socket").read(LONG);
        assert_eq!(text.expect("a message").as_deref(), Some("hi"));
    }

    #[test]
    fn a_timeout_after_each_byte_loses_nothing() {
        let (mut client, mut peer) = connected();
        let frames = b"\x01\x02he\x00\x7E\x00\x02ll\x80\x7F\0\0\0\0\0\0\0\x01";
        for byte in frames {
            write(&mut peer, &[*byte]);
            assert_times_out(&mut client);
        }
        write(&mut peer, b"o\x81\x01!");
        let mut next = || client.read(LONG).expect("a message");
        assert_eq!(next().as_deref(), Some("hello"));
        assert_eq!(next().as_deref(), Some("!"));
    }

    #[test]
    fn a_ping_inside_a_fragmented_message_gets_a_pong() {
        let (mut client, mut peer) = connected();
        write(&mut peer, b"\x01\x03one\x89\x04ping\x8A\x00\x80\x03two");
        let text = client.read(LONG).expect("a message");
        assert_eq!(text.as_deref(), Some("onetwo"));
        assert_eq!(read_bytes(&mut peer, 2), [FINAL | PONG, MASKED | 4]);
        assert_eq!(read_masked_body(&mut peer, 4), b"ping");
    }

    #[test]
    fn a_close_ends_the_messages_and_gets_a_close() {
        let (mut client, mut peer) = connected();
        write(&mut peer, b"\x88\x02\x03\xE8");
        assert_eq!(client.read(LONG).expect("a clean end"), None);
        assert_eq!(read_bytes(&mut peer, 2), [FINAL | CLOSE, MASKED | 2]);
        assert_eq!(read_masked_body(&mut peer, 2), b"\x03\xE8");
    }

    #[test]
    fn a_connection_that_ends_inside_a_frame_is_an_error() {
        let (mut client, mut peer) = connected();
        write(&mut peer, b"\x81\x05he");
        drop(peer);
        let error = client.read(LONG).expect_err("half a frame");
        assert_eq!(error.kind(), ErrorKind::UnexpectedEof, "{error}");
    }

    #[test]
    fn a_message_over_the_limit_is_refused_before_its_body_arrives() {
        let mut frame = b"\x81\x7F".to_vec();
        frame.extend((MESSAGE_LIMIT as u64 + 1).to_be_bytes());
        let mut fragments = b"\x01\x01a\x80\x7F".to_vec();
        fragments.extend((MESSAGE_LIMIT as u64).to_be_bytes());
        for frames in [frame, fragments] {
            let error = refusal(&frames);
            assert_eq!(error.to_string(), "the message is too large");
        }
    }

    #[test]
    fn a_frame_that_breaks_the_protocol_is_refused() {
        for (frames, why) in [
            (&b"\xC1\x00"[..], "a frame uses a reserved bit"),
            (b"\x81\x80", "a server frame is masked"),
            (b"\x80\x00", "a frame is out of order"),
            (b"\x01\x01a\x81\x01b", "a frame is out of order"),
            (b"\x82\x00", "a frame is not text"),
            (b"\x09\x00", "a control frame is too large or in fragments"),
            (
                b"\x89\x7E\x00\x7E",
                "a control frame is too large or in fragments",
            ),
            (b"\x81\x01\xFF", "a text is not UTF-8"),
        ] {
            let error = refusal(frames);
            assert_eq!(error.kind(), ErrorKind::InvalidData);
            assert_eq!(error.to_string(), why, "{frames:?}");
        }
    }

    #[test]
    fn a_sent_text_is_one_masked_frame_for_each_length_form() {
        for (size, head) in [
            (125, &b"\x81\xFD"[..]),
            (126, b"\x81\xFE\x00\x7E"),
            (65535, b"\x81\xFE\xFF\xFF"),
            (65536, b"\x81\xFF\0\0\0\0\0\x01\0\0"),
        ] {
            let (mut client, mut peer) = connected();
            let text: String = ('a'..='z').cycle().take(size).collect();
            let reader = std::thread::spawn(move || {
                let head = read_bytes(&mut peer, head.len());
                (head, read_masked_body(&mut peer, size))
            });
            client.send(&text).expect("send the text");
            let (sent_head, sent_body) = reader.join().expect("the peer read the frame");
            assert_eq!(sent_head, head);
            assert!(sent_body == text.as_bytes(), "{size} bytes changed");
        }
    }

    #[test]
    fn each_frame_has_a_new_mask() {
        let (mut client, mut peer) = connected();
        let mut masks = std::collections::HashSet::new();
        for _ in 0..8 {
            client.close().expect("send a frame");
            assert_eq!(read_bytes(&mut peer, 2), [FINAL | CLOSE, MASKED]);
            masks.insert(read_bytes(&mut peer, 4));
        }
        assert!(masks.len() > 1, "{masks:?}");
    }
}
