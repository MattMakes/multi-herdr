use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::{Child, Command, ExitStatus};
use std::time::Duration;

use anyhow::{Context, Result};

use super::{endpoint, BrowserPaths};
use crate::fsx::{self, DirLockGuard};
use crate::runtime::RuntimeContext;

pub const POLL: Duration = Duration::from_millis(20);

pub const HELD_ENV: &str = "HORCH_EXCLUSIVE_HELD";

pub fn held_by_caller() -> bool {
    std::env::var_os(HELD_ENV).is_some_and(|value| value == "1")
}

const NEVER_STALE_BY_AGE: Duration = Duration::MAX;

#[derive(Debug)]
pub enum Turn {
    Held(DirLockGuard),
    Stopped { code: i32 },
}

pub fn exit_code_of_signal(signal: i32) -> i32 {
    128 + signal
}

pub fn acquire(ctx: &RuntimeContext, stop: &dyn Fn() -> Result<Option<i32>>) -> Result<Turn> {
    let paths = BrowserPaths::new(&ctx.paths.state_root);
    let root = paths.root();
    fsx::ensure_private_dir(root)?;
    loop {
        let lock = endpoint::lock(root, "exclusive", NEVER_STALE_BY_AGE, Duration::ZERO);
        if let Some(guard) = lock.context("taking the exclusive browser lock")? {
            return Ok(Turn::Held(guard));
        }
        if let Some(code) = stop()? {
            return Ok(Turn::Stopped { code });
        }
        std::thread::sleep(POLL);
    }
}

pub fn run(argv: &[OsString], next_signal: &dyn Fn() -> Option<i32>) -> Result<i32> {
    let (bin, args) = argv.split_first().context("no command to run")?;
    let mut command = Command::new(bin);
    command.args(args).env(HELD_ENV, "1");
    let own_group = !std::io::stdin().is_terminal();
    if own_group {
        lead_group(&mut command);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("starting {}", bin.to_string_lossy()))?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(exit_code(status));
        }
        while let Some(signal) = next_signal() {
            forward(&child, own_group, signal);
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(unix)]
fn lead_group(command: &mut Command) {
    std::os::unix::process::CommandExt::process_group(command, 0);
}

#[cfg(not(unix))]
fn lead_group(_command: &mut Command) {}

#[cfg(unix)]
fn forward(child: &Child, own_group: bool, signal: i32) {
    let Some(pid) = crate::procid::os_pid(child.id()) else {
        return;
    };
    let target = if own_group { -pid } else { pid };
    // SAFETY: kill takes plain integers and touches no memory; the child is not reaped yet, so its pid
    // names it and no other process.
    unsafe { libc::kill(target, signal) };
}

#[cfg(not(unix))]
fn forward(_child: &Child, _own_group: bool, _signal: i32) {}

#[cfg(unix)]
fn exit_code(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    let killed_by = status.signal().map(exit_code_of_signal);
    status.code().or(killed_by).unwrap_or(1)
}

#[cfg(not(unix))]
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}
