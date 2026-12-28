use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::queue::{Place, Standing};
use super::{browser_dir, endpoint, holder, supervisor, Process};
use crate::fsx::{self, DirLockGuard, PRIVATE_FILE};
use crate::procid;
#[cfg(unix)]
use crate::runtime::process::kill_pgid;
use crate::runtime::RuntimeContext;

pub const POLL: Duration = Duration::from_millis(20);

pub const HELD_ENV: &str = "HORCH_EXCLUSIVE_HELD";

pub const EXIT_AT_LIMIT: i32 = 124;

const COMMAND: &str = "command";
const NEVER_STALE_BY_AGE: Duration = Duration::MAX;
const REPORT_EVERY: Duration = Duration::from_secs(60);
const GRACE_PER_PLACE: Duration = Duration::from_secs(5);
const GRACE_AFTER_TERM: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Turn {
    Held(DirLockGuard),
    Stopped { code: i32 },
}

pub fn exit_code_of_signal(signal: i32) -> i32 {
    128 + signal
}

pub fn acquire(
    ctx: &RuntimeContext,
    work: &str,
    stop: &dyn Fn() -> Result<Option<i32>>,
) -> Result<Turn> {
    let root = browser_dir(&ctx.paths.state_root);
    fsx::ensure_private_dir(&root)?;
    let place = Place::take(&root.join("exclusive.queue"))
        .context("taking a place in line for the exclusive browser lock")?;
    let lock = root.join("exclusive.lock");
    let mut wait = Wait::from(Instant::now());
    loop {
        let standing = place.standing();
        let holder = live_holder(&lock);
        if wait.may_try(standing, holder, Instant::now()) {
            let taken = endpoint::lock(&root, "exclusive", NEVER_STALE_BY_AGE, Duration::ZERO);
            if let Some(guard) = taken.context("taking the exclusive browser lock")? {
                if let Err(e) = holder::record(&guard, ctx, work) {
                    say(&format!(
                        "warning: could not record who holds the browser lock: {e:#}"
                    ));
                }
                return Ok(Turn::Held(guard));
            }
        }
        if let Some(code) = stop()? {
            return Ok(Turn::Stopped { code });
        }
        if wait.must_report(holder, Instant::now()) {
            say(&waiting_line(standing, &lock, holder));
        }
        std::thread::sleep(POLL);
    }
}

pub fn say(message: &str) {
    let _ = writeln!(std::io::stderr(), "horch: {message}");
}

fn waiting_line(standing: Standing, lock: &Path, holder: Option<u32>) -> String {
    let Standing { ahead, waiting } = standing;
    let holder = holder.map_or("no live process".to_string(), |pid| {
        holder::describe(lock, pid)
    });
    format!(
        "waiting for the exclusive browser lock: place {} of {waiting}, held by {holder}",
        ahead + 1
    )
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
    start: Instant,
    reported: Option<Instant>,
    free_since: Option<(Instant, usize)>,
}

impl Wait {
    fn from(start: Instant) -> Wait {
        Wait {
            start,
            reported: None,
            free_since: None,
        }
    }

    fn may_try(&mut self, standing: Standing, holder: Option<u32>, now: Instant) -> bool {
        let ahead = standing.ahead;
        let line_stood_still = self.free_since.filter(|(_, then)| *then == ahead);
        self.free_since = match holder {
            Some(_) => None,
            None => line_stood_still.or(Some((now, ahead))),
        };
        let places = u32::try_from(ahead).unwrap_or(u32::MAX);
        let grace = GRACE_PER_PLACE.saturating_mul(places);
        self.free_since
            .is_some_and(|(since, _)| now - since >= grace)
    }

    fn must_report(&mut self, holder: Option<u32>, now: Instant) -> bool {
        let is_first_sight_of_a_holder = self.reported.is_none() && holder.is_some();
        let last = self.reported.unwrap_or(self.start);
        let is_due = is_first_sight_of_a_holder || now - last >= REPORT_EVERY;
        if is_due {
            self.reported = Some(now);
        }
        is_due
    }
}

pub fn run(
    lock: &DirLockGuard,
    argv: &[OsString],
    limit: Duration,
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
    let started = Instant::now();
    if let Err(e) = record_command(lock, &child) {
        say(&format!(
            "warning: could not record the command that holds the browser lock: {e:#}"
        ));
    }
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(exit_code(status));
        }
        if started.elapsed() >= limit {
            say(&format!(
                "ending pid {}, because it held the exclusive browser lock for its limit of {} s: {}. If it was still at work, give it a longer limit: horch browser run-exclusive --limit <seconds> -- <command>",
                child.id(),
                limit.as_secs(),
                holder::shown_command(argv)
            ));
            end(&mut child, own_group)?;
            return Ok(EXIT_AT_LIMIT);
        }
        while let Some(signal) = next_signal() {
            forward(&child, own_group, signal);
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(unix)]
fn end(child: &mut Child, own_group: bool) -> Result<()> {
    let pid = child.id();
    let started = procid::start_time(pid).unwrap_or(0);
    let group_remains = || own_group && procid::is_same_group(pid, started);
    forward(child, own_group, libc::SIGTERM);
    let term_sent = Instant::now();
    while term_sent.elapsed() < GRACE_AFTER_TERM {
        if child.try_wait()?.is_some() && !group_remains() {
            return Ok(());
        }
        std::thread::sleep(POLL);
    }
    if group_remains() {
        kill_pgid(pid);
    }
    child.kill()?;
    child.wait()?;
    Ok(())
}

#[cfg(not(unix))]
fn end(child: &mut Child, _own_group: bool) -> Result<()> {
    child.kill()?;
    child.wait()?;
    Ok(())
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
    fn a_waiting_command_reports_when_it_sees_a_holder_and_then_once_a_minute() {
        let seconds_with_a_line = |holder_from: u64| -> Vec<u64> {
            let start = Instant::now();
            let mut wait = Wait::from(start);
            let is_reported = |secs: &u64| {
                let holder = HOLDER.filter(|_| *secs >= holder_from);
                wait.must_report(holder, start + Duration::from_secs(*secs))
            };
            (0..=130).filter(is_reported).collect()
        };
        assert_eq!(seconds_with_a_line(0), [0, 60, 120]);
        assert_eq!(seconds_with_a_line(5), [5, 65, 125]);
        assert_eq!(seconds_with_a_line(u64::MAX), [60, 120]);
    }

    #[test]
    fn a_line_about_a_lock_with_no_holder_record_still_names_the_pid() {
        let old_lock = tempfile::tempdir().unwrap();
        assert_eq!(
            waiting_line(SECOND, old_lock.path(), HOLDER),
            "waiting for the exclusive browser lock: place 2 of 3, held by pid 41"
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

    #[test]
    fn a_line_that_moved_starts_the_wait_for_a_free_lock_again() {
        let start = Instant::now();
        let mut wait = Wait::from(start);
        let mut may_try = |ahead, secs| {
            let standing = Standing { ahead, waiting: 4 };
            let now = start + Duration::from_secs(secs);
            wait.may_try(standing, None, now)
        };
        assert!(!may_try(3, 0));
        assert!(!may_try(1, 16));
        assert!(!may_try(1, 20));
        assert!(may_try(1, 21));
    }
}
