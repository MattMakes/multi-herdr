use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::TcpStream;

const TEXT: u8 = 0x81;
const CLOSE: u8 = 0x88;
const MASKED: u8 = 0x80;
const ACCEPT_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const BASE64_DIGITS: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub enum Message {
    Text(String),
    Close,
}

pub fn accept(stream: TcpStream) -> Result<ServerSocket> {
    let mut socket = ServerSocket { stream };
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.extend(socket.take::<1>()?);
    }
    let head = String::from_utf8_lossy(&head);
    let key = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("sec-websocket-key"))
        .map(|(_, key)| key.trim())
        .ok_or_else(|| invalid("the request has no WebSocket key"))?;
    let answer = switching_protocols(key);
    socket.stream.write_all(answer.as_bytes())?;
    Ok(socket)
}

pub fn switching_protocols(key: &str) -> String {
    let accept = base64(&sha1(format!("{key}{ACCEPT_GUID}").as_bytes()));
    format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    )
}

pub struct ServerSocket {
    pub stream: TcpStream,
}

impl ServerSocket {
    pub fn read(&mut self) -> Result<Message> {
        self.stream.peek(&mut [0])?;
        let [first, second] = self.take()?;
        if second & MASKED == 0 {
            return Err(invalid("a client frame has no mask"));
        }
        let size = match second & !MASKED {
            126 => u64::from(u16::from_be_bytes(self.take()?)),
            127 => u64::from_be_bytes(self.take()?),
            short => u64::from(short),
        };
        let mask: [u8; 4] = self.take()?;
        let mut body = vec![0; size as usize];
        self.fill(&mut body)?;
        for (byte, mask) in body.iter_mut().zip(mask.iter().cycle()) {
            *byte ^= mask;
        }
        match first {
            TEXT => String::from_utf8(body)
                .map(Message::Text)
                .map_err(|_| invalid("a text is not UTF-8")),
            CLOSE => {
                let _ = self.write_frame(CLOSE, &body);
                Ok(Message::Close)
            }
            _ => Err(invalid("the test server reads only whole texts and closes")),
        }
    }

    pub fn send(&mut self, text: &str) -> Result<()> {
        self.write_frame(TEXT, text.as_bytes())
    }

    fn write_frame(&mut self, first: u8, body: &[u8]) -> Result<()> {
        let mut frame = vec![first];
        match body.len() {
            size @ 0..=125 => frame.push(size as u8),
            size @ 126..=0xFFFF => {
                frame.push(126);
                frame.extend((size as u16).to_be_bytes());
            }
            size => {
                frame.push(127);
                frame.extend((size as u64).to_be_bytes());
            }
        }
        frame.extend(body);
        self.stream.write_all(&frame)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.fill(&mut bytes)?;
        Ok(bytes)
    }

    fn fill(&mut self, mut bytes: &mut [u8]) -> Result<()> {
        while !bytes.is_empty() {
            match self.stream.read(bytes) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(size) => bytes = &mut bytes[size..],
                Err(error) if is_retry(error.kind()) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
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

fn sha1(message: &[u8]) -> [u8; 20] {
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend((message.len() as u64 * 8).to_be_bytes());
    let mut state = [
        0x6745_2301u32,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    for block in padded.chunks(64) {
        let mixed = sha1_rounds(state, block);
        for (word, mixed) in state.iter_mut().zip(mixed) {
            *word = word.wrapping_add(mixed);
        }
    }
    let mut digest = [0; 20];
    for (bytes, word) in digest.chunks_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn sha1_rounds(state: [u32; 5], block: &[u8]) -> [u32; 5] {
    let mut words = [0u32; 80];
    for (word, bytes) in words.iter_mut().zip(block.chunks(4)) {
        *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    for i in 16..80 {
        words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = state;
    for (round, word) in words.into_iter().enumerate() {
        let (mix, constant) = match round / 20 {
            0 => ((b & c) | (!b & d), 0x5A82_7999),
            1 => (b ^ c ^ d, 0x6ED9_EBA1),
            2 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6),
        };
        let next = [a.rotate_left(5), mix, e, constant, word]
            .into_iter()
            .fold(0, u32::wrapping_add);
        (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
    }
    [a, b, c, d, e]
}

fn base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let byte = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for place in 0..4 {
            text.push(match place <= group.len() {
                true => char::from(BASE64_DIGITS[(bits >> (18 - 6 * place) & 0x3F) as usize]),
                false => '=',
            });
        }
    }
    text
}
