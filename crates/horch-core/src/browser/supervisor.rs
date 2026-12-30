use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use crate::clock::civil::{DateTime, Utc};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;

use super::endpoint::{lock, Browser};
use super::{BrowserRuntime, DevTools, LaunchSpec, Process};
use crate::exeid::exe_identity;
use crate::fsx::{self, DirLockGuard, PRIVATE_FILE};
use crate::procid::Stop;
use crate::runtime::RuntimeContext;
use crate::taskledger::watchdog::{record_exe, LockHolder};

const ACTIVITY_GRACE_SECS: i64 = 60;
const STOP_GRACE: Duration = Duration::from_secs(5);
const STOP_POLL: Duration = Duration::from_millis(50);
const REST: Duration = Duration::from_millis(100);
const SUPERVISOR_STALE_AFTER: Duration = Duration::from_secs(365 * 24 * 3600);
const EXE_RECORD_GRACE_SECS: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    AlreadyRuns,
    Terminated,
    ChromeGone,
    IdleStopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Stopped,
    WasStopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopError {
    StillRuns { pid: Option<u32> },
}

impl std::fmt::Display for StopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let StopError::StillRuns { pid } = self;
        let pid = pid.map_or("unknown".to_string(), |pid| pid.to_string());
        write!(f, "the shared Chrome (pid {pid}) did not stop")
    }
}

impl std::error::Error for StopError {}

pub fn supervise(
    ctx: &RuntimeContext,
    runtime: &dyn BrowserRuntime,
    idle_timeout: Option<Duration>,
    stop: &dyn Fn() -> bool,
) -> Result<Outcome> {
    let browser = Browser::new(ctx, runtime);
    let root = browser.paths.root();
    fsx::ensure_private_dir(root)?;
    let guard = lock(root, "supervisor", SUPERVISOR_STALE_AFTER, Duration::ZERO)?;
    let Some(guard) = guard else {
        return Ok(Outcome::AlreadyRuns);
    };
    let exe = ctx.bins.current_exe.as_deref().and_then(exe_identity);
    record_exe(&guard, exe.as_ref())?;
    let supervisor = Supervisor {
        browser,
        idle_timeout: idle_timeout.unwrap_or(ctx.settings.browser.idle_timeout),
        idle_since: None,
        guard: Some(guard),
        stop,
    };
    Ok(supervisor.run())
}

pub fn stop(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime, force: bool) -> Result<Stopped> {
    let browser = Browser::new(ctx, runtime);
    if !browser.paths.root().exists() {
        return Ok(Stopped::WasStopped);
    }
    let _lock = browser.wait_for_start_lock()?;
    if browser.live().is_none() {
        browser.recorded_state()?;
    }
    let supervisors = browser.supervisors();
    for supervisor in &supervisors {
        runtime.signal(*supervisor, Stop::Term);
    }
    let stopped = browser.stop_chrome(force)?;
    for supervisor in supervisors {
        if !browser.wait(|| !browser.is_running(supervisor)) {
            runtime.signal(supervisor, Stop::Kill);
        }
    }
    browser.clear()?;
    Ok(stopped)
}

struct Supervisor<'a> {
    browser: Browser<'a>,
    idle_timeout: Duration,
    idle_since: Option<DateTime<Utc>>,
    guard: Option<DirLockGuard>,
    stop: &'a dyn Fn() -> bool,
}

impl Supervisor<'_> {
    fn run(mut self) -> Outcome {
        let mut last_problem = None;
        while !(self.stop)() {
            let problem = match self.poll() {
                Ok(Some(outcome)) => return outcome,
                Ok(None) => None,
                Err(e) => Some(format!("horch browser supervise: {e:#}")),
            };
            if problem != last_problem {
                problem.iter().for_each(|text| eprintln!("{text}"));
                last_problem = problem;
            }
            self.rest();
        }
        Outcome::Terminated
    }

    fn rest(&self) {
        let runtime = self.browser.runtime;
        let until = runtime.now() + self.browser.ctx.settings.browser.poll;
        loop {
            let left = until.saturating_duration_since(runtime.now());
            if left.is_zero() || (self.stop)() {
                return;
            }
            runtime.sleep(left.min(REST));
        }
    }

    fn poll(&mut self) -> Result<Option<Outcome>> {
        let live = self.browser.live();
        if !self.is_over(live.as_ref())? {
            return Ok(None);
        }
        let Some(_lock) = self.browser.lock_start(Duration::ZERO)? else {
            return Ok(None);
        };
        if (self.stop)() {
            return Ok(Some(Outcome::Terminated));
        }
        let live = self.browser.live();
        if !self.is_over(live.as_ref())? {
            return Ok(None);
        }
        let outcome = match live {
            Some(_) => {
                self.browser.stop_chrome(false)?;
                Outcome::IdleStopped
            }
            None => Outcome::ChromeGone,
        };
        self.browser.clear()?;
        drop(self.guard.take());
        Ok(Some(outcome))
    }

    fn is_over(&mut self, live: Option<&DevTools>) -> Result<bool> {
        let Some(live) = live else {
            let recorded = self.browser.recorded_state()?;
            let recorded = recorded.and_then(|s| s.chrome.process());
            return Ok(!recorded.is_some_and(|p| self.browser.is_running(p)));
        };
        if self.browser.is_active(live) {
            self.idle_since = None;
            let _ = std::fs::remove_file(self.browser.paths.idle_since());
            return Ok(false);
        }
        let now = self.browser.runtime.utc_now();
        let since = match self.idle_since {
            Some(since) => since,
            None => {
                let stamp = crate::clock::stamp(now);
                let path = self.browser.paths.idle_since();
                fsx::write_atomic(&path, stamp.as_bytes(), PRIVATE_FILE)?;
                *self.idle_since.insert(now)
            }
        };
        let idle = (now - since).to_std().unwrap_or_default();
        Ok(idle >= self.idle_timeout)
    }
}

impl Browser<'_> {
    pub(super) fn contexts(&self, live: &DevTools) -> Option<usize> {
        let reply = self.runtime.cdp(live, "Target.getBrowserContexts").ok()?;
        let default = reply.get("defaultBrowserContextId");
        let ids = reply.get("browserContextIds")?.as_array()?;
        Some(ids.iter().filter(|id| Some(*id) != default).count())
    }

    pub(super) fn idle_secs(&self) -> Option<u64> {
        let since = self.read_stamp(&self.paths.idle_since())?;
        u64::try_from((self.runtime.utc_now() - since).num_seconds()).ok()
    }

    pub(super) fn known_supervisor(&self) -> Option<Process> {
        let holder = lock_holder(&self.paths.supervisor_lock());
        holder
            .and_then(|h| process_of(&h))
            .or_else(|| self.state()?.supervisor)
    }

    pub(super) fn supervisor_holds_start_lock(&self) -> bool {
        let starter = self.running_holder(&self.paths.start_lock());
        starter.is_some_and(|starter| {
            let supervisor = self.running_holder(&self.paths.supervisor_lock());
            supervisor.is_some_and(|s| s.pid == starter.pid)
        })
    }

    pub(super) fn supervised(&self) -> bool {
        match self.running_holder(&self.paths.supervisor_lock()) {
            Some(holder) => !holder.binary_replaced(),
            None => {
                let starting = self.state().and_then(|s| s.supervisor);
                starting.is_some_and(|p| self.is_running(p))
            }
        }
    }

    pub(super) fn ensure_supervisor(&self, live: &DevTools) {
        if self.supervised() {
            return;
        }
        if let Err(e) = self.recorded_state() {
            let warning = format!("horch: warning: the shared Chrome has no supervisor: {e:#}");
            fsx::warn_once_per_file(&self.paths.state_file(), &warning);
            return;
        }
        if let Err(e) = self.start_supervisor(live) {
            eprintln!("horch: warning: could not start the supervisor of the shared Chrome: {e:#}");
        }
    }

    fn start_supervisor(&self, live: &DevTools) -> Result<()> {
        let recorded = self.state_of(live);
        let mut state = recorded.unwrap_or_else(|| self.new_state(live, None, None));
        self.end_replaced_supervisor()?;
        let timeout = state.chrome.idle_timeout_secs.to_string();
        let mut args: Vec<OsString> = ["browser", "supervise", "--idle-timeout", &timeout]
            .map(Into::into)
            .to_vec();
        if let Some(fleet) = &self.ctx.herdr.workspace {
            args.extend(["--workspace", fleet.as_str()].map(OsString::from));
        }
        let spec = LaunchSpec {
            bin: self.ctx.bins.exe()?,
            args,
            log: self.paths.supervisor_log(),
        };
        let pid = self
            .runtime
            .spawn_supervisor(&spec)
            .with_context(|| format!("starting {}", spec.bin.display()))?;
        let started = self.runtime.start_time(pid);
        state.supervisor = started.map(|started| Process { pid, started });
        self.record(&state)
    }

    fn end_replaced_supervisor(&self) -> Result<()> {
        let Some(holder) = self.running_holder(&self.paths.supervisor_lock()) else {
            return Ok(());
        };
        if let Some(process) = process_of(&holder) {
            ensure!(
                self.is_a_supervisor(process),
                "the lock of the supervisor names pid {}, which is no supervisor of horch. Remove {}",
                process.pid,
                self.paths.supervisor_lock().display()
            );
            self.runtime.signal(process, Stop::Term);
            if !self.wait(|| !self.is_running(process)) {
                bail!("the old supervisor (pid {}) did not stop", process.pid);
            }
        }
        Ok(())
    }

    fn supervisors(&self) -> Vec<Process> {
        let recorded = self.state().and_then(|s| s.supervisor);
        let mut found = Vec::from_iter(self.known_supervisor());
        found.extend(recorded.filter(|p| !found.contains(p)));
        found.retain(|p| self.is_running(*p) && self.is_a_supervisor(*p));
        found
    }

    fn is_a_supervisor(&self, process: Process) -> bool {
        self.group_has(process, |command| command.contains(" browser supervise"))
    }

    fn is_the_chrome(&self, process: Process) -> bool {
        let state_root = &self.ctx.paths.state_root;
        let profile = self.paths.profile();
        let profile = profile.strip_prefix(state_root).unwrap_or(&profile);
        self.group_has(process, |command| {
            let rest = command.split_once("--user-data-dir=").map(|(_, rest)| rest);
            let folder = rest.and_then(|rest| rest.split(" --").next());
            folder.is_some_and(|folder| Path::new(folder.trim()).ends_with(profile))
        })
    }

    fn group_has(&self, process: Process, is_ours: impl Fn(&str) -> bool) -> bool {
        match self.runtime.group_commands(process) {
            Ok(commands) => commands.iter().any(|command| is_ours(command)),
            Err(_) => cfg!(not(unix)),
        }
    }

    fn running_holder(&self, lock: &Path) -> Option<LockHolder> {
        lock_holder(lock).filter(|h| process_of(h).is_some_and(|p| self.is_running(p)))
    }

    fn is_active(&self, live: &DevTools) -> bool {
        self.has_client(live) || self.has_recent_activity()
    }

    fn has_client(&self, live: &DevTools) -> bool {
        let reply = self.runtime.cdp(live, "Target.getTargets").ok();
        let targets = reply
            .as_ref()
            .and_then(|r| r.get("targetInfos")?.as_array());
        targets.is_none_or(|targets| targets.iter().any(may_be_attached))
    }

    fn has_recent_activity(&self) -> bool {
        let touched = self.read_stamp(&self.paths.activity());
        let age = touched.map(|t| (self.runtime.utc_now() - t).num_seconds().abs());
        age.is_some_and(|secs| secs < ACTIVITY_GRACE_SECS)
    }

    fn read_stamp(&self, path: &Path) -> Option<DateTime<Utc>> {
        crate::clock::parse(&fsx::read_regular_bounded(path).ok()??)
    }

    fn stop_chrome(&self, force: bool) -> Result<Stopped> {
        let live = self.live();
        let state = match &live {
            Some(live) => self.state_of(live),
            None => self.recorded_state()?,
        };
        let recorded = state.and_then(|s| s.chrome.process());
        let process = recorded.filter(|p| self.is_the_chrome(*p));
        let ended = || match process {
            Some(process) => !self.runtime.group_alive(process),
            None => self.live().is_none(),
        };
        if live.is_none() && process.is_none_or(|p| !self.runtime.group_alive(p)) {
            return Ok(Stopped::WasStopped);
        }
        let term = || process.is_some_and(|p| self.runtime.signal(p, Stop::Term));
        let close = || {
            let reply = live.as_ref().map(|l| self.runtime.cdp(l, "Browser.close"));
            reply.is_some_and(|r| r.is_ok())
        };
        let _ = match force {
            true => term() || close(),
            false => close() || term(),
        };
        if self.wait(ended) {
            return Ok(Stopped::Stopped);
        }
        if let Some(process) = process {
            self.runtime.kill_group(process);
        }
        match self.wait(ended) {
            true => Ok(Stopped::Stopped),
            false => Err(StopError::StillRuns {
                pid: process.map(|p| p.pid),
            }
            .into()),
        }
    }

    fn wait(&self, done: impl Fn() -> bool) -> bool {
        let deadline = self.runtime.now() + STOP_GRACE;
        while !done() {
            if self.runtime.now() >= deadline {
                return false;
            }
            self.runtime.sleep(STOP_POLL);
        }
        true
    }
}

fn may_be_attached(target: &Value) -> bool {
    target.get("attached").and_then(Value::as_bool) != Some(false)
}

fn process_of(holder: &LockHolder) -> Option<Process> {
    let (pid, started) = (holder.pid, holder.started?);
    Some(Process { pid, started })
}

pub(super) fn lock_holder(lock: &Path) -> Option<LockHolder> {
    let read = |name| fsx::read_regular_bounded(&lock.join(name)).ok().flatten();
    let owner: Value = serde_json::from_str(&read("owner")?).ok()?;
    let acquired = owner.get("acquired_at").and_then(Value::as_str);
    let age = acquired
        .and_then(crate::clock::parse)
        .map(|t| Utc::now() - t);
    Some(LockHolder {
        pid: u32::try_from(owner.get("pid")?.as_u64()?).ok()?,
        started: owner.get("started").and_then(Value::as_u64),
        exe: read("exe").and_then(|raw| serde_json::from_str(&raw).ok()),
        recent: age.is_some_and(|age| age.num_seconds() < EXE_RECORD_GRACE_SECS),
    })
}
