use std::io::{self, BufRead, BufReader, Error, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

use super::cdp::{masked_frame, FINAL, TEXT};

const HEAD_LIMIT: usize = 16 * 1024;
const MESSAGE_LIMIT: u64 = 128 * 1024 * 1024;
const SETUP_TIMEOUT: Duration = Duration::from_secs(10);
const CONTEXT_REQUEST: u64 = 1;
const CONTINUATION: u8 = 0x0;
const CONTROL: u8 = 0x8;

pub(super) fn open(ws_url: &str, chrome_port: u16) -> io::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            std::thread::spawn(move || {
                if let Err(e) = serve(client, chrome_port) {
                    eprintln!("horch: warning: a connection to the shared Chrome failed: {e}");
                }
            });
        }
    });
    Ok(ws_url.replacen(&format!(":{chrome_port}/"), &format!(":{port}/"), 1))
}

fn serve(mut client: TcpStream, chrome_port: u16) -> io::Result<()> {
    let mut chrome = TcpStream::connect((Ipv4Addr::LOCALHOST, chrome_port))?;
    if !upgrade(&mut client, &mut chrome)? {
        return Ok(());
    }
    let own_context = create_context(&mut chrome)?;
    let mut replies = chrome.try_clone()?;
    let mut to_client = client.try_clone()?;
    std::thread::spawn(move || {
        let _ = io::copy(&mut replies, &mut to_client);
        let _ = to_client.shutdown(Shutdown::Both);
    });
    let forwarded = forward(&mut BufReader::new(client), &mut chrome, &own_context);
    let _ = chrome.shutdown(Shutdown::Both);
    match forwarded {
        Err(e) if is_gone(e.kind()) => Ok(()),
        other => other,
    }
}

fn upgrade(client: &mut TcpStream, chrome: &mut TcpStream) -> io::Result<bool> {
    chrome.write_all(&read_head(client)?)?;
    let answer = read_head(chrome)?;
    client.write_all(&answer)?;
    Ok(answer.starts_with(b"HTTP/1.1 101"))
}

fn read_head(from: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > HEAD_LIMIT {
            return Err(invalid("the head is too large"));
        }
        head.extend(read_array::<1>(from)?);
    }
    Ok(head)
}

fn create_context(chrome: &mut TcpStream) -> io::Result<String> {
    let request = json!({
        "id": CONTEXT_REQUEST,
        "method": "Target.createBrowserContext",
        "params": {"disposeOnDetach": true},
    });
    chrome.write_all(&masked_frame(FINAL | TEXT, request.to_string().as_bytes()))?;
    chrome.set_read_timeout(Some(SETUP_TIMEOUT))?;
    let reply: Value = serde_json::from_slice(&Frame::read(chrome)?.body)?;
    chrome.set_read_timeout(None)?;
    let context = reply["result"]["browserContextId"].as_str();
    context
        .map(str::to_string)
        .ok_or_else(|| invalid("Chrome made no browser context"))
}

fn forward(client: &mut impl BufRead, chrome: &mut impl Write, own: &str) -> io::Result<()> {
    let mut message = Vec::new();
    let mut kind = TEXT;
    while !client.fill_buf()?.is_empty() {
        let frame = Frame::read(client)?;
        if frame.opcode() >= CONTROL {
            chrome.write_all(&masked_frame(frame.first, &frame.body))?;
            continue;
        }
        if frame.opcode() != CONTINUATION {
            kind = frame.opcode();
        }
        message.extend_from_slice(&frame.body);
        if message.len() as u64 > MESSAGE_LIMIT {
            return Err(invalid("the message is too large"));
        }
        if frame.first & FINAL != 0 {
            let whole = tethered(std::mem::take(&mut message), own);
            chrome.write_all(&masked_frame(FINAL | kind, &whole))?;
        }
    }
    Ok(())
}

fn tethered(message: Vec<u8>, own: &str) -> Vec<u8> {
    let Ok(mut command) = serde_json::from_slice::<Value>(&message) else {
        return message;
    };
    match command["method"].as_str() {
        Some("Target.createBrowserContext") => {
            command["params"]["disposeOnDetach"] = Value::Bool(true);
        }
        Some("Target.createTarget") if command["params"]["browserContextId"].is_null() => {
            command["params"]["browserContextId"] = Value::from(own);
        }
        _ => return message,
    }
    command.to_string().into_bytes()
}

struct Frame {
    first: u8,
    body: Vec<u8>,
}

impl Frame {
    fn read(from: &mut impl Read) -> io::Result<Frame> {
        let [first, second] = read_array(from)?;
        let len = match second & 0x7F {
            126 => u64::from(u16::from_be_bytes(read_array(from)?)),
            127 => u64::from_be_bytes(read_array(from)?),
            short => u64::from(short),
        };
        let len = usize::try_from(len)
            .ok()
            .filter(|_| len <= MESSAGE_LIMIT)
            .ok_or_else(|| invalid("the frame is too large"))?;
        let mask: [u8; 4] = match second & 0x80 {
            0 => [0; 4],
            _ => read_array(from)?,
        };
        let mut body = vec![0; len];
        from.read_exact(&mut body)?;
        body.iter_mut()
            .zip(mask.iter().cycle())
            .for_each(|(byte, key)| *byte ^= key);
        Ok(Frame { first, body })
    }

    fn opcode(&self) -> u8 {
        self.first & 0x0F
    }
}

fn read_array<const N: usize>(from: &mut impl Read) -> io::Result<[u8; N]> {
    let mut array = [0; N];
    from.read_exact(&mut array)?;
    Ok(array)
}

fn is_gone(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::BrokenPipe
    )
}

fn invalid(why: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    use serde_json::{json, Value};

    use super::*;

    const WAIT: Duration = Duration::from_secs(120);
    const PATH: &str = "/devtools/browser/fake";
    const SWITCHED: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\n\r\n";

    #[derive(Debug, PartialEq)]
    enum Seen {
        Message(Value),
        Gone,
    }

    struct FakeChrome {
        seen: Receiver<Seen>,
    }

    impl FakeChrome {
        fn tethered() -> (FakeChrome, Client) {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let (send, seen) = mpsc::channel();
            std::thread::spawn(move || answer(listener, &send));
            let ws_url = open(&format!("ws://127.0.0.1:{port}{PATH}"), port).unwrap();
            (FakeChrome { seen }, Client::connect(&ws_url))
        }

        fn next(&self) -> Seen {
            self.seen.recv_timeout(WAIT).unwrap()
        }

        fn message(&self) -> Value {
            match self.next() {
                Seen::Message(message) => message,
                Seen::Gone => panic!("the connection ended"),
            }
        }

        fn command_of_the_client(&self) -> Value {
            loop {
                let message = self.message();
                if message["id"] != OWN_ID {
                    return message;
                }
            }
        }
    }

    const OWN_ID: u64 = 1;

    fn answer(listener: TcpListener, seen: &Sender<Seen>) {
        let (mut stream, _) = listener.accept().unwrap();
        read_until_blank_line(&mut stream);
        stream.write_all(SWITCHED).unwrap();
        let mut contexts = 0;
        while let Some(body) = read_message(&mut stream) {
            let message: Value = serde_json::from_slice(&body).unwrap();
            if message["method"] == "Target.createBrowserContext" {
                contexts += 1;
            }
            let reply = json!({"id": message["id"], "result": {"browserContextId": format!("context-{contexts}")}});
            write_frame(&mut stream, reply.to_string().as_bytes(), None);
            seen.send(Seen::Message(message)).unwrap();
        }
        let _ = seen.send(Seen::Gone);
    }

    struct Client(TcpStream);

    impl Client {
        fn connect(ws_url: &str) -> Client {
            let address = ws_url.strip_prefix("ws://").unwrap();
            let (address, path) = address.split_once('/').unwrap();
            let mut stream = TcpStream::connect(address).unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            write!(stream, "GET /{path} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
            read_until_blank_line(&mut stream);
            Client(stream)
        }

        fn send(&mut self, command: &Value) {
            write_frame(
                &mut self.0,
                command.to_string().as_bytes(),
                Some([1, 2, 3, 4]),
            );
        }

        fn reply(&mut self) -> Value {
            serde_json::from_slice(&read_message(&mut self.0).unwrap()).unwrap()
        }
    }

    fn read_until_blank_line(stream: &mut TcpStream) {
        let mut head = Vec::new();
        let mut byte = [0u8];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
    }

    fn write_frame(stream: &mut TcpStream, body: &[u8], mask: Option<[u8; 4]>) {
        let masked = if mask.is_some() { 0x80 } else { 0 };
        let mut frame = vec![0x81, masked | 127];
        frame.extend((body.len() as u64).to_be_bytes());
        let mask = mask.inspect(|mask| frame.extend(mask)).unwrap_or_default();
        frame.extend(body.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        stream.write_all(&frame).unwrap();
    }

    fn read_message(stream: &mut TcpStream) -> Option<Vec<u8>> {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).ok()?;
        let len = match head[1] & 0x7F {
            126 => u64::from(u16::from_be_bytes(read_array(stream))),
            127 => u64::from_be_bytes(read_array(stream)),
            short => u64::from(short),
        };
        let mask = match head[1] & 0x80 {
            0 => [0; 4],
            _ => read_array(stream),
        };
        let mut body = vec![0; usize::try_from(len).unwrap()];
        stream.read_exact(&mut body).unwrap();
        body.iter_mut()
            .zip(mask.iter().cycle())
            .for_each(|(b, m)| *b ^= m);
        Some(body)
    }

    fn read_array<const N: usize>(stream: &mut TcpStream) -> [u8; N] {
        let mut array = [0; N];
        stream.read_exact(&mut array).unwrap();
        array
    }

    fn command(method: &str, params: Value) -> Value {
        json!({"id": 7, "method": method, "params": params})
    }

    #[test]
    fn a_context_of_a_client_is_disposed_when_its_connection_ends() {
        let (chrome, mut client) = FakeChrome::tethered();

        client.send(&command("Target.createBrowserContext", json!({})));

        let got = chrome.command_of_the_client();
        assert_eq!(got["params"], json!({"disposeOnDetach": true}));
    }

    #[test]
    fn a_tab_with_no_context_opens_in_a_context_that_ends_with_the_connection() {
        let (chrome, mut client) = FakeChrome::tethered();

        client.send(&command("Target.createTarget", json!({"url": "a:b"})));

        let own = chrome.message();
        assert_eq!(own["method"], "Target.createBrowserContext");
        assert_eq!(own["params"], json!({"disposeOnDetach": true}));
        let got = chrome.message();
        assert_eq!(
            got["params"],
            json!({"url": "a:b", "browserContextId": "context-1"})
        );
    }

    #[test]
    fn other_commands_and_replies_pass_unchanged() {
        let (chrome, mut client) = FakeChrome::tethered();
        let long = "x".repeat(70_000);
        for sent in [
            command("Target.createTarget", json!({"browserContextId": "other"})),
            command("Runtime.evaluate", json!({ "expression": long })),
        ] {
            client.send(&sent);

            assert_eq!(chrome.command_of_the_client(), sent);
            assert_eq!(client.reply()["id"], 7);
        }
    }

    #[test]
    fn the_connection_to_chrome_ends_when_the_client_is_gone() {
        let (chrome, mut client) = FakeChrome::tethered();
        client.send(&command("Target.createTarget", json!({})));
        chrome.command_of_the_client();

        drop(client);

        assert_eq!(chrome.next(), Seen::Gone);
    }
}
