use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::lock;
use horch_core::{clock, fsx};
use serde::{Deserialize, Serialize};
use tiny_http::{Method, Request};

use super::collector::Live;

mod agents;
mod api;
mod assets;
mod security;
mod snapshot;
mod sse;
mod writes;

const SERVER_FILE: &str = "server.json";
const FIRST_PORT: u16 = 4690;
const LAST_PORT: u16 = 4699;
const WORKERS: usize = 4;
const QUEUE: usize = 32;
const POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub schema: u32,
    pub url: String,
    pub host: String,
    pub port: u16,
    pub pid: u32,
    pub pid_start: Option<u64>,
    pub token: String,
    pub started_at: String,
}

pub struct Ctx {
    pub live: Live,
    pub info: ServerInfo,
    pub state_root: PathBuf,
    pub started: Instant,
    pub runtime: RuntimeContext,
}

pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub page: bool,
}

impl Reply {
    pub fn json(status: u16, value: &serde_json::Value) -> Reply {
        Reply {
            status,
            content_type: "application/json",
            body: value.to_string().into_bytes(),
            page: false,
        }
    }

    pub fn error(status: u16, message: &str) -> Reply {
        Reply::json(status, &serde_json::json!({ "error": message }))
    }

    pub fn not_found() -> Reply {
        Reply::error(404, "not found")
    }
}

pub fn respond(request: Request, reply: Reply) {
    let mut response = tiny_http::Response::from_data(reply.body).with_status_code(reply.status);
    for header in security::headers(reply.content_type, reply.page) {
        response.add_header(header);
    }
    let _ = request.respond(response);
}

pub struct Server {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    file: PathBuf,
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
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.file);
    }
}

pub fn server_file(state_root: &Path) -> PathBuf {
    horch_core::telemetry::dir(state_root).join(SERVER_FILE)
}

pub fn start(ctx: &RuntimeContext, live: Live) -> Option<Server> {
    let file = server_file(&ctx.paths.state_root);
    match try_start(ctx, live, &file) {
        Ok(server) => Some(server),
        Err(e) => {
            eprintln!("horch: warning: telemetry HTTP server did not start: {e:#}");
            let _ = std::fs::remove_file(&file);
            None
        }
    }
}

fn try_start(ctx: &RuntimeContext, live: Live, file: &Path) -> Result<Server> {
    let ports = candidates(ctx.settings.telemetry_port, previous_port(file));
    let (http, port) = bind(&ports)?;
    let me = lock::this_process(&clock::now_stamp(), ctx);
    let info = ServerInfo {
        schema: 1,
        url: format!("http://127.0.0.1:{port}/"),
        host: "127.0.0.1".into(),
        port,
        pid: me.pid,
        pid_start: me.pid_start,
        token: horch_core::mint_uuid().replace('-', ""),
        started_at: me.started_at,
    };
    let text = serde_json::to_string_pretty(&info)?;
    fsx::write_atomic(file, text.as_bytes(), 0o600)
        .with_context(|| format!("writing {}", file.display()))?;
    let ctx = Arc::new(Ctx {
        live,
        info,
        state_root: ctx.paths.state_root.clone(),
        started: Instant::now(),
        runtime: ctx.clone(),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let url = ctx.info.url.clone();
    Ok(Server {
        threads: spawn(http, ctx, Arc::clone(&stop)),
        stop,
        file: file.to_path_buf(),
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

pub fn bind(ports: &[u16]) -> Result<(tiny_http::Server, u16)> {
    let mut last = anyhow!("no port to try");
    for &port in ports {
        match tiny_http::Server::http(("127.0.0.1", port)) {
            Ok(http) => {
                let bound = http.server_addr().to_ip().map_or(port, |a| a.port());
                return Ok((http, bound));
            }
            Err(e) => last = anyhow!("binding 127.0.0.1:{port}: {e}"),
        }
    }
    Err(last)
}

fn spawn(http: tiny_http::Server, ctx: Arc<Ctx>, stop: Arc<AtomicBool>) -> Vec<JoinHandle<()>> {
    let (tx, rx) = mpsc::sync_channel::<Request>(QUEUE);
    let rx = Arc::new(Mutex::new(rx));
    let mut threads: Vec<JoinHandle<()>> = (0..WORKERS)
        .map(|_| {
            let (rx, ctx) = (Arc::clone(&rx), Arc::clone(&ctx));
            std::thread::spawn(move || work(&rx, &ctx))
        })
        .collect();
    threads.push(std::thread::spawn(move || accept(&http, &tx, &stop)));
    threads
}

fn accept(http: &tiny_http::Server, tx: &SyncSender<Request>, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        if let Ok(Some(request)) = http.recv_timeout(POLL) {
            queue(tx, request);
        }
    }
}

fn queue(tx: &SyncSender<Request>, request: Request) {
    if let Err(TrySendError::Full(request) | TrySendError::Disconnected(request)) =
        tx.try_send(request)
    {
        respond(request, Reply::error(503, "the server is busy"));
    }
}

fn work(rx: &Mutex<Receiver<Request>>, ctx: &Arc<Ctx>) {
    loop {
        let next = rx.lock().unwrap_or_else(PoisonError::into_inner).recv();
        match next {
            Ok(request) => handle(ctx, request),
            Err(_) => return,
        }
    }
}

fn handle(ctx: &Arc<Ctx>, request: Request) {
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

fn get(ctx: &Arc<Ctx>, request: Request, path: &str, query: &str) {
    if path == "/api/stream" {
        return sse::stream(ctx, request);
    }
    let reply = if path == "/" {
        assets::page(&ctx.info)
    } else if path == "/api/snapshot" {
        snapshot::reply(ctx)
    } else if path == "/api/agents" {
        agents::list(ctx)
    } else if let Some(asset) = path.strip_prefix("/assets/") {
        assets::reply(asset)
    } else if let Some(route) = path.strip_prefix("/api/") {
        api::get(ctx, route, query)
    } else {
        Reply::not_found()
    };
    respond(request, reply)
}

fn post(ctx: &Arc<Ctx>, mut request: Request, path: &str) {
    let body = match security::read_post(&mut request, &ctx.info) {
        Ok(body) => body,
        Err(reply) => return respond(request, reply),
    };
    let reply = match path {
        "/api/quota/override" => writes::quota_override(ctx, &body),
        "/api/refresh" => writes::refresh(ctx, &body),
        "/api/focus" => agents::focus(ctx, &body),
        _ => Reply::not_found(),
    };
    respond(request, reply)
}

#[cfg(test)]
mod tests;
