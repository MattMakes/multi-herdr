use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use super::{BrowserPaths, BrowserRuntime, BrowserState, ChromeProcess, DevTools, LaunchSpec};
use crate::fsx::{self, DirLock, PRIVATE_FILE};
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
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowserStatus {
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointError {
    NoChrome,
    Exited { code: Option<i32>, log: PathBuf },
    StartTimeout { attempts: u32, log: PathBuf },
    Unresponsive { pid: u32 },
}

impl std::fmt::Display for EndpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EndpointError::NoChrome => {
                write!(
                    f,
                    "no Google Chrome found; pass --chrome or set HORCH_CHROME_BIN"
                )
            }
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
    match browser.live() {
        Some(live) => browser.existing(&live),
        None => browser.start(options),
    }
}

pub fn status(ctx: &RuntimeContext, runtime: &dyn BrowserRuntime) -> BrowserStatus {
    let browser = Browser::new(ctx, runtime);
    let live = browser.live();
    let state = match &live {
        Some(live) => browser.state_of(live),
        None => browser.state(),
    };
    let process = state.as_ref().and_then(|s| s.pid.zip(s.started));
    let settings = &ctx.settings.browser;
    let recorded_timeout = live.as_ref().and(state).map(|s| s.idle_timeout_secs);
    BrowserStatus {
        running: live.is_some(),
        pid: process.map(|(pid, _)| pid),
        pid_alive: process.map(|(pid, started)| runtime.is_same(pid, started)),
        http_url: live.as_ref().map(DevTools::http_url),
        ws_url: live.as_ref().map(DevTools::ws_url),
        profile: browser.paths.profile(),
        pages: live.as_ref().and_then(|l| browser.pages(l)),
        contexts: None,
        supervisor: None,
        idle_secs: None,
        idle_timeout_secs: recorded_timeout.unwrap_or(settings.idle_timeout.as_secs()),
        guard: GuardStatus {
            count: None,
            limit: settings.guard_limit,
        },
    }
}

struct Browser<'a> {
    ctx: &'a RuntimeContext,
    runtime: &'a dyn BrowserRuntime,
    paths: BrowserPaths,
}

impl<'a> Browser<'a> {
    fn new(ctx: &'a RuntimeContext, runtime: &'a dyn BrowserRuntime) -> Browser<'a> {
        Browser {
            ctx,
            runtime,
            paths: BrowserPaths::new(&ctx.paths.state_root),
        }
    }

    fn live(&self) -> Option<DevTools> {
        let raw = fsx::read_regular_bounded(&self.paths.port_file()).ok()??;
        let found = DevTools::parse(&raw)?;
        let version = self.json(&found, "/json/version")?;
        let answered = version.get("webSocketDebuggerUrl")?.as_str()? == found.ws_url();
        answered.then_some(found)
    }

    fn json(&self, devtools: &DevTools, path: &str) -> Option<Value> {
        let body = self.runtime.http_get(devtools.port, path).ok()?;
        serde_json::from_str(&body).ok()
    }

    fn pages(&self, live: &DevTools) -> Option<usize> {
        let list = self.json(live, "/json/list")?;
        let is_page = |t: &&Value| t.get("type").and_then(Value::as_str) == Some("page");
        Some(list.as_array()?.iter().filter(is_page).count())
    }

    fn state(&self) -> Option<BrowserState> {
        let raw = fsx::read_regular_bounded(&self.paths.state_file()).ok()??;
        serde_json::from_str(&raw).ok()
    }

    fn state_of(&self, live: &DevTools) -> Option<BrowserState> {
        self.state().filter(|s| s.ws_url == live.ws_url())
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

    fn existing(&self, live: &DevTools) -> Result<Endpoint> {
        self.touch()?;
        let pid = self.state_of(live).and_then(|s| s.pid);
        Ok(self.endpoint(live, pid, false))
    }

    fn touch(&self) -> Result<()> {
        let stamp = format!("{}\n", crate::clock::now_stamp());
        fsx::write_atomic(&self.paths.activity(), stamp.as_bytes(), PRIVATE_FILE)
            .context("recording browser activity")
    }

    fn start(&self, options: &EndpointOptions) -> Result<Endpoint> {
        fsx::ensure_private_dir(self.paths.root())?;
        let _lock = DirLock::acquire(self.paths.root(), "start", LOCK_STALE_AFTER, LOCK_TIMEOUT)?;
        if let Some(live) = self.await_recorded()? {
            return self.existing(&live);
        }
        let spec = self.launch_spec(options)?;
        let (live, pid) = self.launch(&spec)?;
        self.record(&live, pid, options)?;
        self.touch()?;
        Ok(self.endpoint(&live, pid, pid.is_some()))
    }

    fn await_recorded(&self) -> Result<Option<DevTools>> {
        let recorded = self.state().and_then(|s| s.pid.zip(s.started));
        let deadline = self.runtime.now() + START_TIMEOUT;
        loop {
            if let Some(live) = self.live() {
                return Ok(Some(live));
            }
            let running = recorded.filter(|(pid, start)| self.runtime.is_same(*pid, *start));
            let Some((pid, _)) = running else {
                return Ok(None);
            };
            if self.runtime.now() >= deadline {
                return Err(EndpointError::Unresponsive { pid }.into());
            }
            self.runtime.sleep(START_POLL);
        }
    }

    fn launch_spec(&self, options: &EndpointOptions) -> Result<LaunchSpec> {
        let bin = options.chrome.clone().or_else(|| self.ctx.chrome_bin());
        let profile = self.paths.profile();
        let mut user_data_dir = OsString::from("--user-data-dir=");
        user_data_dir.push(&profile);
        let mut args = vec!["--headless".into(), "--remote-debugging-port=0".into()];
        args.push(user_data_dir);
        args.extend(FLAGS_AFTER_PROFILE.map(OsString::from));
        fsx::ensure_private_dir(&profile)?;
        Ok(LaunchSpec {
            bin: bin.ok_or(EndpointError::NoChrome)?,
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
        let path = self.paths.port_file();
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("removing {}", path.display()))
            }
            _ => Ok(()),
        }
    }

    fn record(&self, live: &DevTools, pid: Option<u32>, options: &EndpointOptions) -> Result<()> {
        let idle_timeout = options
            .idle_timeout
            .unwrap_or(self.ctx.settings.browser.idle_timeout);
        let state = BrowserState {
            pid,
            started: pid.and_then(|pid| self.runtime.start_time(pid)),
            port: live.port,
            ws_url: live.ws_url(),
            profile: self.paths.profile(),
            launched_at: crate::clock::now_stamp(),
            idle_timeout_secs: idle_timeout.as_secs(),
        };
        let json = serde_json::to_vec_pretty(&state)?;
        fsx::write_atomic(&self.paths.state_file(), &json, PRIVATE_FILE)
            .context("recording the shared Chrome")
    }
}
