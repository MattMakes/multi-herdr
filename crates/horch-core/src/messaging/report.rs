#[cfg(unix)]
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::thread::JoinHandle;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use anyhow::Context;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::brief::Brief;
use crate::execution::ReportTarget;
#[cfg(unix)]
use crate::harness::prime::MAX_SOCKET_BYTES;

pub const ENV: &str = "HORCH_REPORT_SOCKET";

pub const MAX_REQUEST: usize = 16 * 1024;

#[cfg(unix)]
const READ_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(unix)]
const ACCEPT_WAIT: Duration = Duration::from_millis(50);

pub fn socket_path(state_root: &Path, record_id: &str) -> PathBuf {
    state_root
        .join("report")
        .join(format!("{}.sock", super::file_safe(record_id)))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "lowercase", deny_unknown_fields)]
pub enum Request {
    Progress { text: String },
    Tell { to: String, text: String },
    Done { text: String },
    Message { name: String },
}

impl Request {
    fn text(&self) -> &str {
        match self {
            Request::Progress { text } | Request::Tell { text, .. } | Request::Done { text } => {
                text
            }
            Request::Message { name } => name,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Reply {
    fn refused(error: impl Into<String>) -> Reply {
        Reply {
            error: Some(error.into()),
            ..Reply::default()
        }
    }
}

pub fn target(brief: &Brief) -> Option<String> {
    if let Some(controller) = &brief.controller {
        return Some(controller.clone());
    }
    (brief.report_to == ReportTarget::Orchestrator).then(|| "orchestrator".to_string())
}

pub type Executor = dyn Fn(&Request) -> Result<Option<String>> + Send + Sync;

pub fn handle(line: &[u8], report_to: Option<&str>, exec: &Executor) -> Reply {
    if line.len() > MAX_REQUEST {
        return Reply::refused(format!(
            "the request is over {MAX_REQUEST} bytes; send a shorter text"
        ));
    }
    let request: Request = match serde_json::from_slice(line) {
        Ok(r) => r,
        Err(e) => {
            return Reply::refused(format!(
                "not a report request ({e}); \
                 only progress, tell, message and done work in this pane"
            ))
        }
    };
    if request.text().trim().is_empty() {
        return Reply::refused("the text is empty");
    }
    if let Request::Tell { to, .. } = &request {
        match report_to {
            Some(target) if target == to => {}
            Some(target) => {
                return Reply::refused(format!("this pane reports only to {target}, not to {to}"))
            }
            None => return Reply::refused("this pane has no report target"),
        }
    }
    match exec(&request) {
        Ok(text) => Reply {
            ok: true,
            error: None,
            text,
        },
        Err(e) => Reply::refused(format!("{e:#}")),
    }
}

#[cfg(unix)]
fn read_request(stream: &UnixStream, limit: Duration) -> std::io::Result<Vec<u8>> {
    let end = Instant::now() + limit;
    let mut line = Vec::new();
    let mut chunk = [0; 4096];
    while line.len() <= MAX_REQUEST {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        let mut source = stream;
        let read = source.read(&mut chunk)?;
        let newline = chunk[..read].iter().position(|b| *b == b'\n');
        line.extend_from_slice(&chunk[..newline.unwrap_or(read)]);
        if read == 0 || newline.is_some() {
            break;
        }
    }
    Ok(line)
}

#[cfg(unix)]
pub(super) type Answer = dyn Fn(std::io::Result<Vec<u8>>, &Arc<AtomicBool>) -> String + Send;

#[cfg(unix)]
fn require_short(path: &Path) -> Result<()> {
    let length = path.as_os_str().len();
    if length > MAX_SOCKET_BYTES {
        bail!(
            "the socket path {} has {length} bytes, and the limit is {MAX_SOCKET_BYTES} bytes; \
             set HORCH_STATE_DIR to a shorter folder",
            path.display()
        );
    }
    Ok(())
}

#[cfg(unix)]
fn serve_one(stream: UnixStream, answer: &Answer, stop: &Arc<AtomicBool>) {
    if stream.set_nonblocking(false).is_err() {
        return;
    }
    let mut text = answer(read_request(&stream, READ_TIMEOUT), stop);
    text.push('\n');
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let _ = (&stream).write_all(text.as_bytes());
}

#[cfg(unix)]
pub struct Server {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(unix)]
impl Server {
    pub fn start(path: PathBuf, report_to: Option<String>, exec: Box<Executor>) -> Result<Server> {
        Server::serve(
            path,
            Box::new(move |line, _stop| {
                let reply = match line {
                    Ok(line) => handle(&line, report_to.as_deref(), exec.as_ref()),
                    Err(e) => Reply::refused(format!("reading the request: {e}")),
                };
                serde_json::to_string(&reply).unwrap_or_default()
            }),
        )
    }

    pub(super) fn serve(path: PathBuf, answer: Box<Answer>) -> Result<Server> {
        require_short(&path)?;
        let dir = path.parent().context("the socket has no folder")?;
        crate::fsx::ensure_private_dir(dir)?;
        if path.exists() {
            std::fs::remove_file(&path)
                .with_context(|| format!("removing the old socket {}", path.display()))?;
        }
        let listener = UnixListener::bind(&path)
            .with_context(|| format!("binding the socket {}", path.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => serve_one(stream, answer.as_ref(), &flag),
                    Err(_) => std::thread::sleep(ACCEPT_WAIT),
                }
            }
        });
        Ok(Server {
            path,
            stop,
            thread: Some(thread),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(unix)]
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(not(unix))]
pub fn send(_path: &Path, _request: &Request) -> Result<Option<String>> {
    bail!("the report socket needs a Unix host")
}

#[cfg(unix)]
pub fn send(path: &Path, request: &Request) -> Result<Option<String>> {
    let mut stream = UnixStream::connect(path)
        .with_context(|| format!("connecting to the report socket {}", path.display()))?;
    let mut line = serde_json::to_vec(request)?;
    if line.len() > MAX_REQUEST {
        bail!("the text is over {MAX_REQUEST} bytes; send a shorter text");
    }
    line.push(b'\n');
    stream.write_all(&line)?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    if reply.is_empty() {
        if matches!(request, Request::Done { .. }) {
            eprintln!("horch done: the worker is closing this pane");
            return Ok(None);
        }
        bail!("the report socket closed without an answer");
    }
    let reply: Reply = serde_json::from_str(&reply).context("reading the report answer")?;
    match reply.error {
        None if reply.ok => Ok(reply.text),
        error => bail!("{}", error.unwrap_or_else(|| "refused".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::io::{BufRead, BufReader, Write};
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    fn recorder() -> (Arc<Mutex<Vec<Request>>>, Box<Executor>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let exec: Box<Executor> = Box::new(move |r: &Request| {
            log.lock().unwrap().push(r.clone());
            Ok(None)
        });
        (seen, exec)
    }

    fn line(v: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&v).unwrap()
    }

    fn brief(report_to: crate::execution::ReportTarget, controller: Option<&str>) -> Brief {
        let raw = serde_json::json!({
            "role": "intake-auditor-1", "teammate": "intake-auditor", "agent": "claude",
            "model": "opus", "record_id": "r1", "session_id": "", "resume": false,
            "project_dir": "/p", "report_to": report_to, "controller": controller,
        });
        Brief::from_json(&raw.to_string()).unwrap()
    }

    #[test]
    fn the_controller_is_the_only_tell_target_of_its_roles() {
        use crate::execution::ReportTarget;
        let spawned = brief(ReportTarget::Orchestrator, Some("skill-importer-1"));
        assert_eq!(target(&spawned).as_deref(), Some("skill-importer-1"));
        let tell = |to: &str| line(serde_json::json!({"verb": "tell", "to": to, "text": "x"}));
        let (seen, exec) = recorder();
        let to = target(&spawned);
        assert!(handle(&tell("skill-importer-1"), to.as_deref(), exec.as_ref()).ok);
        let reply = handle(&tell("orchestrator"), to.as_deref(), exec.as_ref());
        assert_eq!(
            reply.error.as_deref(),
            Some("this pane reports only to skill-importer-1, not to orchestrator")
        );
        assert_eq!(seen.lock().unwrap().len(), 1);

        let plain = brief(ReportTarget::Orchestrator, None);
        assert_eq!(target(&plain).as_deref(), Some("orchestrator"));
        assert_eq!(target(&brief(ReportTarget::None, None)), None);
    }

    #[test]
    fn each_verb_runs_once() {
        let (seen, exec) = recorder();
        for v in [
            serde_json::json!({"verb": "progress", "text": "step 1"}),
            serde_json::json!({"verb": "tell", "to": "orchestrator", "text": "hi"}),
            serde_json::json!({"verb": "done", "text": "finished"}),
        ] {
            let reply = handle(&line(v), Some("orchestrator"), exec.as_ref());
            assert_eq!(
                reply,
                Reply {
                    ok: true,
                    error: None,
                    text: None
                }
            );
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                Request::Progress {
                    text: "step 1".into()
                },
                Request::Tell {
                    to: "orchestrator".into(),
                    text: "hi".into()
                },
                Request::Done {
                    text: "finished".into()
                },
            ]
        );
    }

    #[test]
    fn a_message_request_names_only_a_message_and_gets_its_text() {
        let exec: Box<Executor> = Box::new(|r: &Request| match r {
            Request::Message { name } => Ok(Some(format!("text of {name}"))),
            _ => bail!("not a message request"),
        });
        let ask = |v| handle(&line(v), None, exec.as_ref());
        let reply = ask(serde_json::json!({"verb": "message", "name": "m.md"}));
        assert!(reply.ok);
        assert_eq!(reply.text.as_deref(), Some("text of m.md"));
        for bad in [
            serde_json::json!({"verb": "message"}),
            serde_json::json!({"verb": "message", "name": " "}),
            serde_json::json!({"verb": "message", "name": "m.md", "role": "orchestrator"}),
            serde_json::json!({"verb": "message", "name": "m.md", "workspace": "w2"}),
        ] {
            let reply = ask(bad);
            assert!(!reply.ok && reply.text.is_none(), "{reply:?}");
        }
    }

    #[test]
    fn an_unknown_verb_or_key_is_refused() {
        let (seen, exec) = recorder();
        for v in [
            serde_json::json!({"verb": "spawn", "text": "opus"}),
            serde_json::json!({"verb": "progress", "text": "x", "role": "orchestrator"}),
            serde_json::json!({"text": "x"}),
        ] {
            let reply = handle(&line(v), Some("orchestrator"), exec.as_ref());
            assert!(!reply.ok);
            assert!(
                reply.error.unwrap().contains("not a report request"),
                "refusal names the cause"
            );
        }
        let reply = handle(b"progress hi", Some("orchestrator"), exec.as_ref());
        assert!(!reply.ok);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn an_oversize_request_or_an_empty_text_is_refused() {
        let (seen, exec) = recorder();
        let text = "x".repeat(MAX_REQUEST);
        let reply = handle(
            &line(serde_json::json!({"verb": "progress", "text": text})),
            Some("orchestrator"),
            exec.as_ref(),
        );
        assert!(reply.error.unwrap().contains("over 16384 bytes"));
        let reply = handle(
            &line(serde_json::json!({"verb": "done", "text": "  "})),
            Some("orchestrator"),
            exec.as_ref(),
        );
        assert_eq!(reply.error.as_deref(), Some("the text is empty"));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn tell_reaches_only_the_report_target() {
        let (seen, exec) = recorder();
        let tell = line(serde_json::json!({"verb": "tell", "to": "intake-writer", "text": "x"}));
        let reply = handle(&tell, Some("orchestrator"), exec.as_ref());
        assert_eq!(
            reply.error.as_deref(),
            Some("this pane reports only to orchestrator, not to intake-writer")
        );
        let tell = line(serde_json::json!({"verb": "tell", "to": "orchestrator", "text": "x"}));
        let reply = handle(&tell, None, exec.as_ref());
        assert_eq!(
            reply.error.as_deref(),
            Some("this pane has no report target")
        );
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn an_executor_error_reaches_the_client() {
        let exec: Box<Executor> = Box::new(|_: &Request| bail!("the ledger is locked"));
        let reply = handle(
            &line(serde_json::json!({"verb": "progress", "text": "x"})),
            None,
            exec.as_ref(),
        );
        assert_eq!(reply.error.as_deref(), Some("the ledger is locked"));
    }

    #[test]
    fn the_socket_path_is_per_record_under_the_state_root() {
        assert_eq!(
            socket_path(Path::new("/s"), "r1"),
            PathBuf::from("/s/report/r1.sock")
        );
        assert_eq!(
            socket_path(Path::new("/s"), "../x"),
            PathBuf::from("/s/report/___x.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_socket_is_success_only_for_done() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let path = tmp.path().join("r.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let mute = std::thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
            }
        });
        send(&path, &Request::Done { text: "x".into() }).unwrap();
        let err = send(&path, &Request::Progress { text: "x".into() }).unwrap_err();
        assert!(
            err.to_string().contains("closed without an answer"),
            "{err}"
        );
        mute.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_client_that_sends_1_byte_at_a_time_cannot_pass_the_read_limit() {
        let (server, mut client) = UnixStream::pair().unwrap();
        let drip = std::thread::spawn(move || {
            while client.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let start = std::time::Instant::now();

        let err = read_request(&server, Duration::from_millis(200)).unwrap_err();

        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(
            matches!(
                err.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ),
            "{err}"
        );
        drop(server);
        drip.join().unwrap();
    }

    #[cfg(unix)]
    fn short_tmp() -> tempfile::TempDir {
        tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap()
    }

    #[cfg(unix)]
    fn server_at(path: &Path) -> Server {
        let (_, exec) = recorder();
        Server::start(path.to_path_buf(), None, exec).unwrap()
    }

    #[cfg(unix)]
    fn assert_drop_is_bounded(server: Server) {
        let (done, dropped) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(server);
            let _ = done.send(());
        });
        dropped
            .recv_timeout(Duration::from_secs(5))
            .expect("the drop did not return");
    }

    #[cfg(unix)]
    #[test]
    fn the_drop_returns_when_the_socket_file_is_gone() {
        let tmp = short_tmp();
        let path = socket_path(tmp.path(), "r1");
        let server = server_at(&path);
        std::fs::remove_file(&path).unwrap();
        assert_drop_is_bounded(server);
    }

    #[cfg(unix)]
    #[test]
    fn the_drop_returns_when_another_listener_has_the_path() {
        let tmp = short_tmp();
        let path = socket_path(tmp.path(), "r1");
        let server = server_at(&path);
        std::fs::remove_file(&path).unwrap();
        let _other = UnixListener::bind(&path).unwrap();
        assert_drop_is_bounded(server);
    }

    #[cfg(unix)]
    #[test]
    fn a_socket_path_over_the_limit_is_refused_by_name() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("s".repeat(100)), "r1");
        let (_, exec) = recorder();
        let err = Server::start(path.clone(), None, exec).err().unwrap();
        let text = format!("{err:#}");
        assert!(text.contains(&path.display().to_string()), "{text}");
        assert!(text.contains("103 bytes"), "{text}");
        assert!(text.contains("HORCH_STATE_DIR"), "{text}");
        assert!(!path.parent().unwrap().exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_server_answers_over_the_socket_and_removes_it_on_drop() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let path = socket_path(tmp.path(), "r1");
        let (seen, exec) = recorder();
        let server = Server::start(path.clone(), Some("orchestrator".into()), exec).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        send(
            &path,
            &Request::Progress {
                text: "step 1".into(),
            },
        )
        .unwrap();
        let err = send(
            &path,
            &Request::Tell {
                to: "sonnet-1".into(),
                text: "x".into(),
            },
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("reports only to orchestrator"),
            "{err}"
        );
        let err = send(
            &path,
            &Request::Done {
                text: "x".repeat(MAX_REQUEST),
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("over 16384 bytes"), "{err}");
        let mut raw = UnixStream::connect(&path).unwrap();
        let mut long = vec![b'x'; MAX_REQUEST + 10];
        long.push(b'\n');
        let _ = raw.write_all(&long);
        let mut reply = String::new();
        BufReader::new(raw).read_line(&mut reply).unwrap();
        assert!(reply.contains("over 16384 bytes"), "{reply}");
        assert_eq!(seen.lock().unwrap().len(), 1);
        drop(server);
        assert!(!path.exists());
    }
}
