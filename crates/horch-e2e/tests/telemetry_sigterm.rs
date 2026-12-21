#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use horch_e2e::harness::Harness;
use serde_json::Value;

const STOP_LIMIT: Duration = horch_e2e::harness::DEADLINE;
const REPEATED_STOPS: usize = 10;

fn within<T>(what: &str, limit: Duration, mut f: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + limit;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < until, "no {what} within {limit:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn blocked_teammates(h: &mut Harness) -> std::path::PathBuf {
    let dir = h.root.join("blocked-teammates");
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("blocked.md");
    let path = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `path` is a NUL-terminated C string that outlives the call.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    h.set("HORCH_TEAMMATES_DIR", dir.to_string_lossy());
    fifo
}

fn reader_waits_on(fifo: &Path) -> Option<File> {
    std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(fifo)
        .ok()
}

fn served_port(h: &Harness) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(h.state.join("telemetry/server.json")).ok()?;
    let info: Value = serde_json::from_str(&text).ok()?;
    let port = u16::try_from(info["port"].as_u64()?).ok()?;
    Some((port, info["token"].as_str()?.to_string()))
}

fn served_pid(h: &Harness) -> Option<u32> {
    let text = std::fs::read_to_string(h.state.join("telemetry/server.json")).ok()?;
    let info: Value = serde_json::from_str(&text).ok()?;
    u32::try_from(info["pid"].as_u64()?).ok()
}

fn open_get(port: u16, path: &str) -> TcpStream {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    tcp.write_all(raw.as_bytes()).unwrap();
    let mut first = [0u8; 12];
    tcp.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"HTTP/1.1 200", "GET {path}");
    tcp
}

fn terminate(child: &Child) {
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    // SAFETY: `pid` is the live child this test spawned and has not reaped.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
}

fn terminate_until_exit(child: &mut Child) -> ExitStatus {
    let until = Instant::now() + STOP_LIMIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= until {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the collector still ran {STOP_LIMIT:?} after the first SIGTERM");
        }
        terminate(child);
    }
}

fn exit_within(child: &mut Child, limit: Duration) -> ExitStatus {
    within("exit after SIGTERM", limit, || child.try_wait().unwrap())
}

#[test]
fn sigterm_ends_the_collector_while_its_skill_graph_loads_and_clients_stay_connected() {
    let mut h = Harness::new("tsigterm");
    let fifo = blocked_teammates(&mut h);
    let mut child = h
        .horch(&["telemetry"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _writer = within("skill graph load", STOP_LIMIT, || reader_waits_on(&fifo));
    let (port, _) = within("telemetry/server.json", STOP_LIMIT, || served_port(&h));
    let _idle = open_get(port, "/api/snapshot");
    let _events = open_get(port, "/api/stream");
    terminate(&child);
    let status = exit_within(&mut child, STOP_LIMIT);
    assert!(status.success(), "{status:?}");
}

#[test]
fn repeated_sigterms_end_the_collector() {
    let h = Harness::new("tsigterm-rep");
    for round in 0..REPEATED_STOPS {
        let mut child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        within(
            "telemetry/server.json of this collector",
            STOP_LIMIT,
            || (served_pid(&h)? == pid).then_some(()),
        );
        let status = terminate_until_exit(&mut child);
        assert!(status.success(), "round {round}: {status:?}");
    }
}
