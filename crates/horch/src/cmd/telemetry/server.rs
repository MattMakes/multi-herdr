use std::io;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::lock;
use horch_core::{clock, fsx};
use serde::{Deserialize, Serialize};

use self::http::{Conn, Method, Next, Request};
use self::key_socket::KeySocket;
use self::security::PageLock;
use self::workflows::PartSearch;
use super::collector::Live;

pub use self::key_socket::write_link;

mod agents;
mod api;
mod assets;
pub(crate) mod http;
mod key_socket;
mod runs;
mod runs_file;
pub(crate) mod security;
mod snapshot;
mod sse;
mod workflows;
mod writes;

const SERVER_FILE: &str = "server.json";
const FIRST_PORT: u16 = 4690;
const LAST_PORT: u16 = 4699;
pub(crate) const CONNECTIONS: usize = 64;
pub(crate) const IDLE: Duration = Duration::from_secs(30);
const ACCEPT_PAUSE: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub schema: u32,
    pub url: String,
    pub host: String,
    pub port: u16,
    pub pid: u32,
    pub pid_start: Option<u64>,
    pub started_at: String,
}

pub struct Ctx {
    pub live: Live,
    pub info: ServerInfo,
    pub lock: PageLock,
    pub state_root: PathBuf,
    pub started: Instant,
    pub runtime: RuntimeContext,
    pub part_search: PartSearch,
}

const JSON: &str = "application/json";

pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub page: bool,
    pub download: Option<String>,
}

impl Reply {
    pub fn json(status: u16, value: &serde_json::Value) -> Reply {
        Reply {
            status,
            content_type: JSON,
            body: value.to_string().into_bytes(),
            page: false,
            download: None,
        }
    }

    pub fn file(name: String, text: String) -> Reply {
        Reply {
            status: 200,
            content_type: JSON,
            body: text.into_bytes(),
            page: false,
            download: Some(name),
        }
    }

    pub fn error(status: u16, message: &str) -> Reply {
        Reply::json(status, &serde_json::json!({ "error": message }))
    }

    pub fn not_found() -> Reply {
        Reply::error(404, "not found")
    }
}

pub fn respond(request: Request<'_>, reply: Reply) {
    let mut headers: Vec<(&str, &str)> = security::headers(reply.content_type, reply.page);
    let download = reply
        .download
        .map(|name| format!("attachment; filename=\"{name}\""));
    headers.extend(
        download
            .iter()
            .map(|value| ("Content-Disposition", value.as_str())),
    );
    request.respond(reply.status, &headers, &reply.body);
}

pub struct Server {
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    file: PathBuf,
    _key_socket: Option<KeySocket>,
    url: String,
}

impl Server {
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        let _ = std::fs::remove_file(&self.file);
    }
}

pub fn server_file(state_root: &Path) -> PathBuf {
    horch_core::telemetry::dir(state_root).join(SERVER_FILE)
}

pub fn start(ctx: &RuntimeContext, live: Live) -> Option<Server> {
    start_with(ctx, live, IDLE)
}

fn start_with(ctx: &RuntimeContext, live: Live, idle: Duration) -> Option<Server> {
    match try_start(ctx, live, idle) {
        Ok(server) => Some(server),
        Err(e) => {
            eprintln!("horch: warning: telemetry HTTP server did not start: {e:#}");
            let _ = std::fs::remove_file(server_file(&ctx.paths.state_root));
            None
        }
    }
}

fn write_private(file: &Path, value: &impl Serialize) -> Result<()> {
    let text = serde_json::to_string_pretty(value)?;
    fsx::write_atomic(file, text.as_bytes(), 0o600)
        .with_context(|| format!("writing {}", file.display()))
}

fn serve_keys(ctx: &Arc<Ctx>) -> Option<KeySocket> {
    match key_socket::serve(Arc::clone(ctx)) {
        Ok(socket) => Some(socket),
        Err(e) => {
            eprintln!("horch: warning: the telemetry page only reads: {e:#}");
            None
        }
    }
}

fn try_start(ctx: &RuntimeContext, live: Live, idle: Duration) -> Result<Server> {
    let file = server_file(&ctx.paths.state_root);
    let ports = candidates(ctx.settings.telemetry_port, previous_port(&file));
    let (listener, port) = bind(&ports)?;
    let me = lock::this_process(&clock::now_stamp(), ctx);
    let info = ServerInfo {
        schema: 1,
        url: format!("http://127.0.0.1:{port}/"),
        host: "127.0.0.1".into(),
        port,
        pid: me.pid,
        pid_start: me.pid_start,
        started_at: me.started_at,
    };
    let ctx = Arc::new(Ctx {
        live,
        info,
        lock: PageLock::new(),
        state_root: ctx.paths.state_root.clone(),
        started: Instant::now(),
        runtime: ctx.clone(),
        part_search: PartSearch::default(),
    });
    let key_socket = serve_keys(&ctx);
    write_private(&file, &ctx.info)?;
    let stop = Arc::new(AtomicBool::new(false));
    let url = ctx.info.url.clone();
    let accept = {
        let stop = Arc::clone(&stop);
        let open = Arc::new(AtomicUsize::new(0));
        spawn_accept(listener, Arc::clone(&stop), move |stream| {
            admit(stream, &ctx, &stop, &open, idle);
        })?
    };
    Ok(Server {
        accept: Some(accept),
        stop,
        file,
        _key_socket: key_socket,
        url,
    })
}

fn previous_port(file: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(file).ok()?;
    let info: ServerInfo = serde_json::from_str(&text).ok()?;
    (info.port >= 1024).then_some(info.port)
}

pub fn candidates(setting: Option<u16>, previous: Option<u16>) -> Vec<u16> {
    if let Some(port) = setting {
        return vec![port];
    }
    previous
        .into_iter()
        .chain(FIRST_PORT..=LAST_PORT)
        .chain([0])
        .collect()
}

pub fn bind(ports: &[u16]) -> Result<(TcpListener, u16)> {
    let mut last = anyhow!("no port to try");
    for &port in ports {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => {
                let bound = listener.local_addr().map_or(port, |a| a.port());
                return Ok((listener, bound));
            }
            Err(e) => last = anyhow!("binding 127.0.0.1:{port}: {e}"),
        }
    }
    Err(last)
}

pub(crate) fn spawn_accept(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    admit: impl Fn(TcpStream) + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    listener.set_nonblocking(true)?;
    Ok(std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            match accept_blocking_stream(&listener) {
                Ok(stream) => admit(stream),
                Err(_) => std::thread::sleep(ACCEPT_PAUSE),
            }
        }
    }))
}

fn accept_blocking_stream(listener: &TcpListener) -> io::Result<TcpStream> {
    let (stream, _) = listener.accept()?;
    stream.set_nonblocking(false)?;
    Ok(stream)
}

pub(crate) struct Slot(Arc<AtomicUsize>);

impl Slot {
    pub(crate) fn take(open: &Arc<AtomicUsize>) -> Option<Slot> {
        let slot = Slot(Arc::clone(open));
        (open.fetch_add(1, Ordering::SeqCst) < CONNECTIONS).then_some(slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn admit(
    stream: TcpStream,
    ctx: &Arc<Ctx>,
    stop: &Arc<AtomicBool>,
    open: &Arc<AtomicUsize>,
    idle: Duration,
) {
    let mut conn = Conn::new(stream, idle);
    let Some(slot) = Slot::take(open) else {
        let reply = Reply::error(503, "the server is busy");
        let headers = security::headers(reply.content_type, reply.page);
        return conn.turn_away(reply.status, &headers, &reply.body);
    };
    let (ctx, stop) = (Arc::clone(ctx), Arc::clone(stop));
    let _ = std::thread::Builder::new()
        .name("telemetry-http".into())
        .spawn(move || {
            serve(&ctx, conn, &stop);
            drop(slot);
        });
}

fn refuse(conn: &mut Conn, reply: Reply) {
    let headers = security::headers(reply.content_type, reply.page);
    conn.refuse(reply.status, &headers, &reply.body);
}

fn serve(ctx: &Arc<Ctx>, mut conn: Conn, stop: &AtomicBool) {
    while conn.open() && !stop.load(Ordering::SeqCst) {
        match conn.next() {
            Next::Request(request) => handle(ctx, request),
            Next::Malformed => refuse(&mut conn, Reply::error(400, "a malformed request")),
            Next::Closed => return,
        }
    }
}

fn handle(ctx: &Arc<Ctx>, request: Request<'_>) {
    if !security::host_ok(request.headers(), ctx.info.port) {
        return respond(request, Reply::error(403, "invalid Host header"));
    }
    let url = request.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    match request.method() {
        Method::Get => get(ctx, request, path, query),
        Method::Post => post(ctx, request, path),
        _ => respond(request, Reply::error(405, "method not allowed")),
    }
}

fn get(ctx: &Arc<Ctx>, request: Request<'_>, path: &str, query: &str) {
    if path == "/api/stream" {
        return sse::stream(ctx, request);
    }
    let reply = if path == "/" {
        assets::page(&ctx.info)
    } else if path == "/api/snapshot" {
        snapshot::reply(ctx)
    } else if path == "/api/agents" {
        agents::list(ctx)
    } else if runs::is_runs_path(path) {
        runs::get(ctx, path, query)
    } else if let Some(reply) = workflows::get(ctx, path, query) {
        reply
    } else if let Some(asset) = path.strip_prefix("/assets/") {
        assets::reply(asset)
    } else if let Some(route) = path.strip_prefix("/api/") {
        api::get(ctx, route, query)
    } else {
        Reply::not_found()
    };
    respond(request, reply)
}

fn post(ctx: &Arc<Ctx>, mut request: Request<'_>, path: &str) {
    if runs::is_runs_path(path) {
        return respond(request, runs::refuse_write());
    }
    let limit = match workflows::takes_a_file(path) {
        true => workflows::BODY_LIMIT,
        false => security::BODY_LIMIT,
    };
    let body = match security::read_post(&mut request, path, ctx.info.port, &ctx.lock, limit) {
        Ok(body) => body,
        Err(reply) => return respond(request, reply),
    };
    let reply = match path {
        security::UNLOCK_PATH => ctx.lock.unlock(&body),
        "/api/quota/override" => writes::quota_override(ctx, &body),
        "/api/refresh" => writes::refresh(ctx, &body),
        "/api/focus" => agents::focus(ctx, &body),
        _ => workflows::post(ctx, path, &body).unwrap_or_else(Reply::not_found),
    };
    respond(request, reply)
}

#[cfg(test)]
mod tests;
