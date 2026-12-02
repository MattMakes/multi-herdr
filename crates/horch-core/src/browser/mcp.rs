use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};

use super::endpoint::{self, EndpointOptions};
use super::OsRuntime;
use crate::runtime::{process, RuntimeContext};

const EXIT_GRACE: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_millis(20);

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
    let spec = ChildSpec::new(ctx, server, &found.ws_url);
    forward(&spec, std::io::stdin().lock(), std::io::stdout())
}

pub fn forward(
    spec: &ChildSpec,
    input: impl BufRead,
    output: impl Write + Send + 'static,
) -> Result<ExitStatus> {
    let mut child = spec.spawn()?;
    let to_child = child.stdin.take().context("the MCP server has no stdin")?;
    let from_child = child
        .stdout
        .take()
        .context("the MCP server has no stdout")?;
    let replies = std::thread::spawn(move || copy_lines(BufReader::new(from_child), output));
    let requests = copy_lines(input, to_child);
    let status = stop(&mut child)?;
    replies
        .join()
        .map_err(|_| anyhow!("the MCP reply thread panicked"))?
        .context("forwarding MCP server replies")?;
    requests.context("forwarding MCP requests")?;
    Ok(status)
}

fn copy_lines(input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.split(b'\n') {
        output.write_all(&line?)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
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
