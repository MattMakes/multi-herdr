use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use super::guard::{self, Census};
use super::install;
use super::{
    BrowserPaths, BrowserRuntime, BrowserState, ChromeProcess, DevTools, LaunchSpec, Process,
    StateFile,
};
use crate::fsx::{self, DirLock, DirLockGuard, FsxError, PRIVATE_FILE};
use crate::runtime::RuntimeContext;

const START_ATTEMPTS: u32 = 3;
const START_TIMEOUT: Duration = Duration::from_secs(15);
const START_POLL: Duration = Duration::from_millis(50);
const LOCK_STALE_AFTER: Duration = Duration::from_secs(300);
const LOCK_TIMEOUT: Duration = Duration::from_secs(120);

const FLAGS_AFTER_PROFILE: [&str; 19] = [
    "--window-size=1024,768",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-sync",
    "--disable-extensions",
    "--disable-smooth-scrolling",
    "--force-color-profile=srgb",
    "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,DialMediaRouteProvider,MacAppCodeSignClone",
    "--metrics-recording-only",
    "--password-store=basic",
    "--use-mock-keychain",
    "--mute-audio",
    "about:blank",
];

#[derive(Debug, Clone, Default)]
pub struct EndpointOptions {
    pub chrome: Option<PathBuf>,
    pub idle_timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub ws_url: String,
    pub http_url: String,
    pub port: u16,
    pub pid: Option<u32>,
    pub profile: PathBuf,
    pub launched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SupervisorStatus {
    pub pid: u32,
    pub alive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuardStatus {
    pub count: Option<usize>,
    pub families: BTreeMap<String, usize>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowserStatus {
    pub fleet: Option<String>,
    pub running: bool,
    pub pid: Option<u32>,
    pub pid_alive: Option<bool>,
    pub http_url: Option<String>,
    pub ws_url: Option<String>,
    pub profile: PathBuf,
    pub pages: Option<usize>,
    pub contexts: Option<usize>,
    pub supervisor: Option<SupervisorStatus>,
    pub idle_secs: Option<u64>,
    pub idle_timeout_secs: u64,
    pub guard: GuardStatus,
    pub left_behind: Vec<LeftBehind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftBehind {
    pub fleet: Option<String>,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointError {
    Exited { code: Option<i32>, log: PathBuf },
    StartTimeout { attempts: u32, log: PathBuf },
    Unresponsive { pid: u32 },
}

impl std::fmt::Display for EndpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EndpointError::Exited { code, log } => {
                let how = code.map_or("on a signal".to_string(), |c| format!("with code {c}"));
                write!(
                    f,
                    "Chrome exited {how} before it was ready; see {}",
                    log.display()
                )
            }
            EndpointError::StartTimeout { attempts, log } => write!(
                f,
                "Chrome did not become ready in {attempts} starts; see {}",
                log.display()
            ),
            EndpointError::Unresponsive { pid } => write!(
                f,
                "the shared Chrome (pid {pid}) runs but does not answer on its debugging port"
            ),
        }
    }
}

impl std::error::Error for EndpointError {}

pub fn ensure(
    ctx: &RuntimeContext,
    runtime: &dyn BrowserRuntime,
    options: &EndpointOptions,
) -> Result<Endpoint> {
    let browser = Browser::new(ctx, runtime);
    if let Some(live) = browser.live() {
        if let Some(found) = browser.attach(&live)? {
            return Ok(found);
        }
    }
    let found = browser.start(options)?;
    if found.launched {
        adopt_left_behind(ctx, runtime);
    }
    Ok(found)
}

fn adopt_left_behind(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) {
    for fleet in other_fleets(ctx) {
        if let Err(e) = adopt(&fleet, runtime) {
            let profile = BrowserPaths::of(&fleet).profile();
            eprintln!(
                "horch: warning: could not adopt the shared Chrome of {}: {e:#}",
                profile.display()
            );
        }
    }
}

fn other_fleets(ctx: &RuntimeContext) -> Vec<RuntimeContext> {
    let own = BrowserPaths::of(ctx);
    super::instances(&ctx.paths.state_root)
        .into_iter()
        .map(|fleet| ctx.in_workspace(fleet))
        .filter(|fleet| BrowserPaths::of(fleet) != own)
        .collect()
}

pub fn status(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) -> BrowserStatus {
    let browser = Browser::new(ctx, runtime);
    let live = browser.live();
    let state = match &live {
        Some(live) => browser.state_of(live),
        None => browser.state(),
    };
    let process = state.as_ref().and_then(|s| s.chrome.process());
    let settings = &ctx.settings.browser;
    let recorded_timeout = live.as_ref().and(state).map(|s| s.chrome.idle_timeout_secs);
    let supervisor = browser.known_supervisor().map(|p| SupervisorStatus {
        pid: p.pid,
        alive: browser.is_running(p),
    });
    let supervised = supervisor.as_ref().is_some_and(|s| s.alive);
    BrowserStatus {
        fleet: ctx.herdr.workspace.as_ref().map(ToString::to_string),
        running: live.is_some(),
        pid: process.map(|p| p.pid),
        pid_alive: process.map(|p| browser.is_running(p)),
        http_url: live.as_ref().map(DevTools::http_url),
        ws_url: live.as_ref().map(DevTools::ws_url),
        profile: browser.paths.profile(),
        pages: live.as_ref().and_then(|l| browser.pages(l)),
        contexts: live.as_ref().and_then(|l| browser.contexts(l)),
        supervisor,
        idle_secs: browser.idle_secs().filter(|_| supervised),
        idle_timeout_secs: recorded_timeout.unwrap_or(settings.idle_timeout.as_secs()),
        guard: browser.guard_status(),
        left_behind: left_behind(ctx, runtime),
    }
}

fn left_behind(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) -> Vec<LeftBehind> {
    let find = |fleet: &RuntimeContext| {
        let browser = Browser::new(fleet, runtime);
        let live = browser.live().filter(|_| !browser.supervised())?;
        Some(LeftBehind {
            fleet: fleet.herdr.workspace.as_ref().map(ToString::to_string),
            pid: browser.existing(&live).pid,
        })
    };
    other_fleets(ctx).iter().filter_map(find).collect()
}

pub fn fleet_chromes(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) -> Option<Census> {
    Browser::new(ctx, runtime).census()
}

pub fn adopt(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) -> Result<bool> {
    let browser = Browser::new(ctx, runtime);
    let Some(live) = browser.live() else {
        return Ok(false);
    };
    if browser.supervised() || browser.supervisor_holds_start_lock() {
        return Ok(false);
    }
    let Some(_lock) = browser.lock_start(Duration::ZERO)? else {
        return Ok(false);
    };
    if browser.live().as_ref() != Some(&live) {
        return Ok(false);
    }
    browser.ensure_supervisor(&live);
    Ok(browser.supervised())
}

pub(super) struct Browser<'a> {
    pub(super) ctx: &'a RuntimeContext,
    pub(super) runtime: &'a dyn BrowserRuntime,
    pub(super) paths: BrowserPaths,
}

pub(super) fn lock(
    root: &Path,
    name: &str,
    stale_after: Duration,
    timeout: Duration,
) -> Result<Option<DirLockGuard>> {
    match DirLock::acquire(root, name, stale_after, timeout) {
        Ok(guard) => Ok(Some(guard)),
        Err(FsxError::LockTimeout { .. }) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl<'a> Browser<'a> {
    pub(super) fn new(ctx: &'a RuntimeContext, runtime: &'a dyn BrowserRuntime) -> Browser<'a> {
        Browser {
            ctx,
            runtime,
            paths: BrowserPaths::of(ctx),
        }
    }

    pub(super) fn is_running(&self, process: Process) -> bool {
        self.runtime.is_same(process.pid, process.started)
    }

    pub(super) fn live(&self) -> Option<DevTools> {
        let raw = fsx::read_regular_bounded(&self.paths.port_file()).ok()??;
        let found = DevTools::parse(&raw)?;
        let version = self.json(&found, "/json/version")?;
        let answered = version.get("webSocketDebuggerUrl")?.as_str()? == found.ws_url();
        answered.then_some(found)
    }

    fn census(&self) -> Option<Census> {
        let lines = self.runtime.processes().ok()?;
        let browser = super::browser_dir(&self.ctx.paths.state_root);
        Some(guard::census(&lines, &browser))
    }

    fn guard_status(&self) -> GuardStatus {
        let found = self.census();
        GuardStatus {
            count: found.as_ref().map(|c| c.count),
            families: found.map(|c| c.families).unwrap_or_default(),
            limit: self.ctx.settings.browser.guard_limit,
        }
    }

    pub(super) fn json(&self, devtools: &DevTools, path: &str) -> Option<Value> {
        let body = self.runtime.http_get(devtools.port, path).ok()?;
        serde_json::from_str(&body).ok()
    }

    fn pages(&self, live: &DevTools) -> Option<usize> {
        let list = self.json(live, "/json/list")?;
        Some(list.as_array()?.iter().filter(|t| is_page(t)).count())
    }

    pub(super) fn state(&self) -> Option<StateFile> {
        self.recorded_state().ok().flatten()
    }

    pub(super) fn recorded_state(&self) -> Result<Option<StateFile>> {
        let path = self.paths.state_file();
        read_state(&path).with_context(|| {
            format!(
                "horch cannot read its record of the shared Chrome and keeps it. \
                 End each Chrome that uses the profile {}, then remove {}",
                self.paths.profile().display(),
                path.display()
            )
        })
    }

    pub(super) fn state_of(&self, live: &DevTools) -> Option<StateFile> {
        self.state().filter(|s| s.chrome.ws_url == live.ws_url())
    }

    fn endpoint(&self, live: &DevTools, pid: Option<u32>, launched: bool) -> Endpoint {
        Endpoint {
            ws_url: live.ws_url(),
            http_url: live.http_url(),
            port: live.port,
            pid,
            profile: self.paths.profile(),
            launched,
        }
    }

    fn existing(&self, live: &DevTools) -> Endpoint {
        let pid = self.state_of(live).and_then(|s| s.chrome.pid);
        self.endpoint(live, pid, false)
    }

    fn attach(&self, live: &DevTools) -> Result<Option<Endpoint>> {
        self.touch()?;
        if self.supervisor_holds_start_lock() {
            return Ok(None);
        }
        if !self.supervised() {
            let lock = self.lock_start(Duration::ZERO)?;
            if self.live().as_ref() != Some(live) {
                return Ok(None);
            }
            if lock.is_some() {
                self.ensure_supervisor(live);
            }
        }
        Ok(Some(self.existing(live)))
    }

    fn touch(&self) -> Result<()> {
        let stamp = format!("{}\n", crate::clock::stamp(self.runtime.utc_now()));
        fsx::write_atomic(&self.paths.activity(), stamp.as_bytes(), PRIVATE_FILE)
            .context("recording browser activity")
    }

    pub(super) fn lock_start(&self, timeout: Duration) -> Result<Option<DirLockGuard>> {
        lock(self.paths.root(), "start", LOCK_STALE_AFTER, timeout)
    }

    pub(super) fn wait_for_start_lock(&self) -> Result<DirLockGuard> {
        fsx::ensure_private_dir(self.paths.root())?;
        let root = self.paths.root();
        Ok(DirLock::acquire(
            root,
            "start",
            LOCK_STALE_AFTER,
            LOCK_TIMEOUT,
        )?)
    }

    fn start(&self, options: &EndpointOptions) -> Result<Endpoint> {
        let bin = match &options.chrome {
            Some(chrome) => Ok(chrome.clone()),
            None => install::binary(self.ctx),
        };
        let _lock = self.wait_for_start_lock()?;
        if let Some(live) = self.await_recorded()? {
            self.touch()?;
            self.ensure_supervisor(&live);
            return Ok(self.existing(&live));
        }
        let spec = self.launch_spec(bin?)?;
        let (live, pid) = self.launch(&spec)?;
        self.record(&self.new_state(&live, pid, options.idle_timeout))?;
        self.touch()?;
        self.ensure_supervisor(&live);
        Ok(self.endpoint(&live, pid, pid.is_some()))
    }

    fn await_recorded(&self) -> Result<Option<DevTools>> {
        let recorded = self.recorded_state()?.and_then(|s| s.chrome.process());
        let deadline = self.runtime.now() + START_TIMEOUT;
        loop {
            if let Some(live) = self.live() {
                return Ok(Some(live));
            }
            let Some(Process { pid, .. }) = recorded.filter(|p| self.is_running(*p)) else {
                return Ok(None);
            };
            if self.runtime.now() >= deadline {
                return Err(EndpointError::Unresponsive { pid }.into());
            }
            self.runtime.sleep(START_POLL);
        }
    }

    fn launch_spec(&self, bin: PathBuf) -> Result<LaunchSpec> {
        let profile = self.paths.profile();
        let mut user_data_dir = OsString::from("--user-data-dir=");
        user_data_dir.push(&profile);
        let mut args = vec!["--headless".into(), "--remote-debugging-port=0".into()];
        args.push(user_data_dir);
        args.extend(FLAGS_AFTER_PROFILE.map(OsString::from));
        fsx::ensure_private_dir(&profile)?;
        Ok(LaunchSpec {
            bin,
            args,
            log: self.paths.log(),
        })
    }

    fn launch(&self, spec: &LaunchSpec) -> Result<(DevTools, Option<u32>)> {
        for _ in 0..START_ATTEMPTS {
            self.remove_port_file()?;
            let mut chrome = self
                .runtime
                .spawn(spec)
                .with_context(|| format!("starting {}", spec.bin.display()))?;
            match self.await_ready(chrome.as_mut(), spec) {
                Ok(Some(ready)) => return Ok(ready),
                Ok(None) => chrome.kill(),
                Err(e) => return Err(e),
            }
        }
        Err(EndpointError::StartTimeout {
            attempts: START_ATTEMPTS,
            log: spec.log.clone(),
        }
        .into())
    }

    fn await_ready(
        &self,
        chrome: &mut dyn ChromeProcess,
        spec: &LaunchSpec,
    ) -> Result<Option<(DevTools, Option<u32>)>> {
        let deadline = self.runtime.now() + START_TIMEOUT;
        loop {
            let exit = chrome.exited().context("waiting for Chrome")?;
            let live = self.live();
            match (exit, live) {
                (None, Some(live)) => return Ok(Some((live, Some(chrome.pid())))),
                (Some(_), Some(live)) => return Ok(Some((live, None))),
                (Some(exit), None) => {
                    let log = spec.log.clone();
                    return Err(EndpointError::Exited {
                        code: exit.code,
                        log,
                    }
                    .into());
                }
                (None, None) if self.runtime.now() >= deadline => return Ok(None),
                (None, None) => self.runtime.sleep(START_POLL),
            }
        }
    }

    fn remove_port_file(&self) -> Result<()> {
        remove_file(&self.paths.port_file())
    }

    pub(super) fn clear(&self) -> Result<()> {
        self.remove_port_file()?;
        remove_file(&self.paths.state_file())
    }

    pub(super) fn new_state(
        &self,
        live: &DevTools,
        pid: Option<u32>,
        idle_timeout: Option<Duration>,
    ) -> StateFile {
        let idle_timeout = idle_timeout.unwrap_or(self.ctx.settings.browser.idle_timeout);
        let chrome = BrowserState {
            pid,
            started: pid.and_then(|pid| self.runtime.start_time(pid)),
            port: live.port,
            ws_url: live.ws_url(),
            profile: self.paths.profile(),
            launched_at: crate::clock::stamp(self.runtime.utc_now()),
            idle_timeout_secs: idle_timeout.as_secs(),
        };
        StateFile {
            chrome,
            supervisor: self.state().and_then(|s| s.supervisor),
        }
    }

    pub(super) fn record(&self, state: &StateFile) -> Result<()> {
        let json = serde_json::to_vec_pretty(state)?;
        fsx::write_atomic(&self.paths.state_file(), &json, PRIVATE_FILE)
            .context("recording the shared Chrome")
    }
}

fn read_state(path: &Path) -> Result<Option<StateFile>> {
    let Some(raw) = fsx::read_text_if_present(path)? else {
        return Ok(None);
    };
    Ok(Some(serde_json::from_str(&raw)?))
}

fn remove_file(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("removing {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn is_page(target: &Value) -> bool {
    target.get("type").and_then(Value::as_str) == Some("page")
}
