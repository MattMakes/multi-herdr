use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Subcommand;
use horch_core::browser::endpoint::{self, BrowserStatus, EndpointOptions};
use horch_core::browser::OsRuntime;
use horch_core::runtime::RuntimeContext;

use crate::output;

#[derive(Subcommand)]
pub enum BrowserCommand {
    /// Print the WebSocket debugger URL of the shared Chrome. Starts it when
    /// none answers.
    Endpoint {
        #[arg(long)]
        json: bool,
        /// The Chrome binary to start. Overrides `HORCH_CHROME_BIN`.
        #[arg(long, value_name = "PATH")]
        chrome: Option<PathBuf>,
        /// Seconds without a client before a Chrome started by this call
        /// stops. Overrides `HORCH_BROWSER_IDLE_TIMEOUT_SECS`.
        #[arg(long, value_name = "SECS")]
        idle_timeout: Option<u64>,
    },

    /// The state of the shared Chrome. Starts nothing.
    Status {
        #[arg(long)]
        json: bool,
    },
}

pub fn run(ctx: &RuntimeContext, command: BrowserCommand) -> Result<()> {
    match command {
        BrowserCommand::Endpoint {
            json,
            chrome,
            idle_timeout,
        } => {
            let options = EndpointOptions {
                chrome,
                idle_timeout: idle_timeout.map(Duration::from_secs),
            };
            let found = endpoint::ensure(ctx, &OsRuntime, &options)?;
            output::println(&match json {
                true => serde_json::to_string_pretty(&found)?,
                false => found.ws_url,
            });
        }
        BrowserCommand::Status { json } => {
            let status = endpoint::status(ctx, &OsRuntime);
            output::println(&match json {
                true => serde_json::to_string_pretty(&status)?,
                false => status_text(&status),
            });
        }
    }
    Ok(())
}

fn status_text(status: &BrowserStatus) -> String {
    let running = if status.running { "running" } else { "stopped" };
    let pid = status.pid.map(|pid| match status.pid_alive {
        Some(true) => format!("{pid} (alive)"),
        _ => format!("{pid} (dead)"),
    });
    let count = |n: Option<usize>| n.map(|n| n.to_string());
    let supervisor = status.supervisor.as_ref().map(|s| match s.alive {
        true => format!("{} (alive)", s.pid),
        false => format!("{} (dead)", s.pid),
    });
    let idle = status.idle_secs.map(|s| format!("{s}s"));
    let or_dash = |v: Option<String>| v.unwrap_or_else(|| "-".to_string());
    [
        format!("shared Chrome: {running}"),
        format!("pid:           {}", or_dash(pid)),
        format!("http:          {}", or_dash(status.http_url.clone())),
        format!("websocket:     {}", or_dash(status.ws_url.clone())),
        format!("profile:       {}", status.profile.display()),
        format!("pages:         {}", or_dash(count(status.pages))),
        format!("contexts:      {}", or_dash(count(status.contexts))),
        format!("supervisor:    {}", or_dash(supervisor)),
        format!(
            "idle:          {} of {}s",
            or_dash(idle),
            status.idle_timeout_secs
        ),
        format!(
            "fleet Chromes: {} (limit {})",
            or_dash(count(status.guard.count)),
            status.guard.limit
        ),
    ]
    .join("\n")
}
