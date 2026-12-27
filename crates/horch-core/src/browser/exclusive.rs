use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::queue::{Place, Standing};
use super::{browser_dir, endpoint, supervisor, Process};
use crate::fsx::{self, DirLockGuard, PRIVATE_FILE};
use crate::procid;
use crate::runtime::RuntimeContext;

pub const POLL: Duration = Duration::from_millis(20);

pub const HELD_ENV: &str = "HORCH_EXCLUSIVE_HELD";

const COMMAND: &str = "command";
const NEVER_STALE_BY_AGE: Duration = Duration::MAX;
const REPORT_EVERY: Duration = Duration::from_secs(60);
const GRACE_PER_PLACE: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Turn {
    Held(DirLockGuard),
    Stopped { code: i32 },
}

pub fn exit_code_of_signal(signal: i32) -> i32 {
    128 + signal
}

pub fn acquire(ctx: &RuntimeContext, stop: &dyn Fn() -> Result<Option<i32>>) -> Result<Turn> {
    let root = browser_dir(&ctx.paths.state_root);
    fsx::ensure_private_dir(&root)?;
    let place = Place::take(&root.join("exclusive.queue"))
        .context("taking a place in line for the exclusive browser lock")?;
    let mut wait = Wait::from(Instant::now());
    loop {
        let standing = place.standing();
        let holder = live_holder(&root.join("exclusive.lock"));
        if wait.may_try(standing, holder, Instant::now()) {
            let lock = endpoint::lock(&root, "exclusive", NEVER_STALE_BY_AGE, Duration::ZERO);
            if let Some(guard) = lock.context("taking the exclusive browser lock")? {
                return Ok(Turn::Held(guard));
            }
        }
        if let Some(code) = stop()? {
            return Ok(Turn::Stopped { code });
        }
        if let Some(line) = wait.report(standing, holder, Instant::now()) {
            let _ = writeln!(std::io::stderr(), "{line}");
        }
        std::thread::sleep(POLL);
    }
}

fn live_holder(lock: &Path) -> Option<u32> {
    let holder = supervisor::lock_holder(lock)?;
    if procid::alive(holder.pid, holder.started) {
        return Some(holder.pid);
    }
    let command = recorded_command(lock)?;
    procid::is_same(command.pid, command.started).then_some(command.pid)
}

fn recorded_command(lock: &Path) -> Option<Process> {
    let raw = fsx::read_regular_bounded(&lock.join(COMMAND)).ok()??;
    serde_json::from_str(&raw).ok()
}

fn record_command(lock: &DirLockGuard, child: &Child) -> Result<()> {
    let pid = child.id();
    let Some(started) = procid::start_time(pid) else {
        return Ok(());
    };
    let record = serde_json::to_vec(&Process { pid, started })?;
    fsx::write_atomic(&lock.path().join(COMMAND), &record, PRIVATE_FILE)?;
    Ok(())
}

struct Wait {
    reported: Instant,
    free_since: Option<Instant>,
}

impl Wait {
    fn from(start: Instant) -> Wait {
        Wait {
            reported: start,
            free_since: None,
        }
    }

    fn may_try(&mut self, standing: Standing, holder: Option<u32>, now: Instant) -> bool {
        self.free_since = match holder {
            Some(_) => None,
            None => self.free_since.or(Some(now)),
        };
        let places = u32::try_from(standing.ahead).unwrap_or(u32::MAX);
        let grace = GRACE_PER_PLACE.saturating_mul(places);
        self.free_since.is_some_and(|since| now - since >= grace)
    }

    fn report(&mut self, standing: Standing, holder: Option<u32>, now: Instant) -> Option<String> {
        if now - self.reported < REPORT_EVERY {
            return None;
        }
        self.reported = now;
        let Standing { ahead, waiting } = standing;
        let holder = holder.map_or("no live process".to_string(), |pid| format!("pid {pid}"));
        Some(format!(
            "horch: waiting for the exclusive browser lock: place {} of {waiting}, held by {holder}",
            ahead + 1
        ))
    }
}

pub fn run(
    lock: &DirLockGuard,
    argv: &[OsString],
    next_signal: &dyn Fn() -> Option<i32>,
) -> Result<i32> {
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
    if let Err(e) = record_command(lock, &child) {
        eprintln!(
            "horch: warning: could not record the command that holds the browser lock: {e:#}"
        );
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    const HOLDER: Option<u32> = Some(41);
    const SECOND: Standing = Standing {
        ahead: 1,
        waiting: 3,
    };

    #[test]
    fn a_waiting_command_reports_its_place_and_the_holder_once_a_minute() {
        let start = Instant::now();
        let mut wait = Wait::from(start);
        let minutes_with_a_line: Vec<u64> = (0..=180)
            .filter(|secs| {
                let now = start + Duration::from_secs(*secs);
                wait.report(SECOND, HOLDER, now).is_some()
            })
            .collect();
        assert_eq!(minutes_with_a_line, [60, 120, 180]);

        let line = wait.report(SECOND, HOLDER, start + Duration::from_secs(240));
        assert_eq!(
            line.unwrap(),
            "horch: waiting for the exclusive browser lock: place 2 of 3, held by pid 41"
        );
    }

    #[test]
    fn a_command_behind_another_tries_only_a_lock_that_stays_free() {
        let start = Instant::now();
        let mut wait = Wait::from(start);
        let mut may_try = |holder, secs| {
            let now = start + Duration::from_secs(secs);
            wait.may_try(SECOND, holder, now)
        };
        assert!(!may_try(None, 0));
        assert!(!may_try(HOLDER, 4));
        assert!(!may_try(None, 5));
        assert!(!may_try(None, 9));
        assert!(may_try(None, 10));
    }
}
