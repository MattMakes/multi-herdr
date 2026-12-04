use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};

use super::endpoint::{self, Browser, EndpointOptions};
use super::OsRuntime;
use crate::runtime::{process, RuntimeContext};

const EXIT_GRACE: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_millis(20);
const REPLAY_TIMEOUT: Duration = Duration::from_secs(10);
const INTERNAL_ERROR: i64 = -32603;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Server {
    Playwright,
    ChromeDevtools,
}

impl Server {
    fn args(self, ws_url: &str) -> Vec<String> {
        let args: &[&str] = match self {
            Server::Playwright => &[
                "@playwright/mcp@latest",
                "--cdp-endpoint",
                ws_url,
                "--isolated",
            ],
            Server::ChromeDevtools => &["chrome-devtools-mcp@latest", "--wsEndpoint", ws_url],
        };
        std::iter::once("-y")
            .chain(args.iter().copied())
            .map(str::to_string)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl ChildSpec {
    pub fn new(ctx: &RuntimeContext, server: Server, ws_url: &str) -> ChildSpec {
        let inherited = &ctx.inherited;
        let program = ctx
            .settings
            .browser
            .mcp_npx
            .clone()
            .or_else(|| {
                process::which(
                    inherited.path.as_deref(),
                    inherited.pathext.as_deref(),
                    "npx",
                )
            })
            .unwrap_or_else(|| PathBuf::from("npx"));
        ChildSpec {
            program,
            args: server.args(ws_url),
        }
    }

    fn spawn(&self) -> Result<Child> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        process::spawn_detached(&mut command)
            .with_context(|| format!("starting the MCP server {}", self.program.display()))
    }
}

pub fn run(ctx: &RuntimeContext, server: Server) -> Result<ExitStatus> {
    let found = endpoint::ensure(ctx, &OsRuntime, &EndpointOptions::default())?;
    let output: Output = Arc::new(Mutex::new(Box::new(std::io::stdout())));
    let link = Link::open(&ChildSpec::new(ctx, server, &found.ws_url), &output, None)?;
    let relay = Relay {
        ctx,
        server,
        output,
        link: Some((link, found.ws_url)),
        handshake: Handshake::default(),
        stale: false,
    };
    relay.serve(std::io::stdin().lock())
}

type Output = Arc<Mutex<Box<dyn Write + Send>>>;

type Awaited = (Value, Sender<()>);

struct Link {
    child: Child,
    to_child: ChildStdin,
    replies: JoinHandle<std::io::Result<()>>,
}

impl Link {
    fn open(spec: &ChildSpec, output: &Output, awaited: Option<Awaited>) -> Result<Link> {
        let mut child = spec.spawn()?;
        let to_child = child.stdin.take().context("the MCP server has no stdin")?;
        let from_child = child
            .stdout
            .take()
            .context("the MCP server has no stdout")?;
        let output = output.clone();
        let replies = std::thread::spawn(move || relay_replies(from_child, &output, awaited));
        Ok(Link {
            child,
            to_child,
            replies,
        })
    }

    fn send(&mut self, line: &[u8]) -> std::io::Result<()> {
        self.to_child.write_all(line)?;
        self.to_child.write_all(b"\n")?;
        self.to_child.flush()
    }

    fn alive(&mut self) -> Result<bool> {
        Ok(self.child.try_wait()?.is_none())
    }

    fn close(self) -> Result<ExitStatus> {
        let Link {
            mut child,
            to_child,
            replies,
        } = self;
        drop(to_child);
        let status = stop(&mut child)?;
        replies
            .join()
            .map_err(|_| anyhow!("the MCP reply thread panicked"))?
            .context("forwarding MCP server replies")?;
        Ok(status)
    }
}

#[derive(Default)]
struct Handshake {
    initialize: Option<(Vec<u8>, Value)>,
    initialized: Option<Vec<u8>>,
}

impl Handshake {
    fn record(&mut self, frame: &Frame, line: &[u8]) {
        match (frame.method.as_deref(), &frame.id) {
            (Some("initialize"), Some(id)) => self.initialize = Some((line.to_vec(), id.clone())),
            (Some("notifications/initialized"), _) => self.initialized = Some(line.to_vec()),
            _ => {}
        }
    }
}

struct Frame {
    method: Option<String>,
    id: Option<Value>,
}

impl Frame {
    fn parse(line: &[u8]) -> Frame {
        let value: Option<Value> = serde_json::from_slice(line).ok();
        let field = |name: &str| value.as_ref().and_then(|v| v.get(name)).cloned();
        Frame {
            method: field("method").and_then(|m| m.as_str().map(str::to_string)),
            id: field("id"),
        }
    }

    fn request_id(&self) -> Option<&Value> {
        self.method.as_ref().and(self.id.as_ref())
    }
}

struct Relay<'a> {
    ctx: &'a RuntimeContext,
    server: Server,
    output: Output,
    link: Option<(Link, String)>,
    handshake: Handshake,
    stale: bool,
}

impl Relay<'_> {
    fn serve(mut self, input: impl BufRead) -> Result<ExitStatus> {
        let served = self.serve_lines(input);
        let status = match self.link.take() {
            Some((link, _)) => link.close()?,
            None => ExitStatus::default(),
        };
        served.map(|()| status)
    }

    fn serve_lines(&mut self, input: impl BufRead) -> Result<()> {
        for line in input.split(b'\n') {
            self.handle(&line.context("forwarding MCP requests")?)?;
        }
        Ok(())
    }

    fn handle(&mut self, line: &[u8]) -> Result<()> {
        let frame = Frame::parse(line);
        self.handshake.record(&frame, line);
        match (self.deliver(&frame, line), frame.request_id()) {
            (Err(e), Some(id)) => self.reply_error(id, &e),
            _ => Ok(()),
        }
    }

    fn deliver(&mut self, frame: &Frame, line: &[u8]) -> Result<()> {
        if frame.method.as_deref() == Some("tools/call") || self.link.is_none() {
            self.refresh()?;
        }
        let (link, _) = self.link.as_mut().context("no MCP server runs")?;
        let sent = link.send(line);
        self.stale |= sent.is_err();
        sent.context("forwarding an MCP request")
    }

    fn refresh(&mut self) -> Result<()> {
        if !self.stale && self.current()? {
            return Ok(());
        }
        let found = endpoint::ensure(self.ctx, &OsRuntime, &EndpointOptions::default())?;
        if let Some((link, _)) = self.link.take() {
            link.close()?;
        }
        self.stale = true;
        self.restart(found.ws_url)?;
        self.stale = false;
        Ok(())
    }

    fn current(&mut self) -> Result<bool> {
        let Some((link, ws_url)) = self.link.as_mut() else {
            return Ok(false);
        };
        let live = Browser::new(self.ctx, &OsRuntime).live();
        Ok(link.alive()? && live.is_some_and(|l| l.ws_url() == *ws_url))
    }

    fn restart(&mut self, ws_url: String) -> Result<()> {
        let spec = ChildSpec::new(self.ctx, self.server, &ws_url);
        let (answered, answer) = mpsc::channel();
        let awaited = self
            .handshake
            .initialize
            .as_ref()
            .map(|(_, id)| (id.clone(), answered));
        let link = Link::open(&spec, &self.output, awaited)?;
        let (link, _) = self.link.insert((link, ws_url));
        let Some((initialize, _)) = &self.handshake.initialize else {
            return Ok(());
        };
        link.send(initialize)
            .context("replaying initialize to the restarted MCP server")?;
        answer.recv_timeout(REPLAY_TIMEOUT).map_err(|_| {
            anyhow!(
                "the restarted MCP server did not answer initialize in {}s",
                REPLAY_TIMEOUT.as_secs()
            )
        })?;
        if let Some(initialized) = &self.handshake.initialized {
            link.send(initialized)
                .context("replaying notifications/initialized to the restarted MCP server")?;
        }
        Ok(())
    }

    fn reply_error(&self, id: &Value, error: &anyhow::Error) -> Result<()> {
        let reply = json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": INTERNAL_ERROR, "message": format!("{error:#}")},
        });
        write_line(&self.output, reply.to_string().as_bytes()).context("writing an MCP error reply")
    }
}

fn relay_replies(
    from_child: ChildStdout,
    output: &Output,
    mut awaited: Option<Awaited>,
) -> std::io::Result<()> {
    for line in BufReader::new(from_child).split(b'\n') {
        let line = line?;
        if let Some(answered) = take_answer(&mut awaited, &line) {
            let _ = answered.send(());
            continue;
        }
        write_line(output, &line)?;
    }
    Ok(())
}

fn take_answer(awaited: &mut Option<Awaited>, line: &[u8]) -> Option<Sender<()>> {
    let (id, _) = awaited.as_ref()?;
    let frame = Frame::parse(line);
    if frame.method.is_some() || frame.id.as_ref() != Some(id) {
        return None;
    }
    awaited.take().map(|(_, answered)| answered)
}

fn write_line(output: &Output, line: &[u8]) -> std::io::Result<()> {
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    output.write_all(line)?;
    output.write_all(b"\n")?;
    output.flush()
}

fn stop(child: &mut Child) -> Result<ExitStatus> {
    let deadline = Instant::now() + EXIT_GRACE;
    let exited = process::wait_until(child, deadline, EXIT_POLL)?;
    process::kill_group(child);
    match exited {
        Some(status) => Ok(status),
        None => Ok(child.wait()?),
    }
}
