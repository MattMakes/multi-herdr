use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use crate::clock::civil::{DateTime, FixedOffset, Utc};
use anyhow::{bail, Context, Result};

use super::backend::Backend;
use super::bins::{BinOverrides, HarnessBins};
use super::fault::Faults;
use super::paths::{nonempty_path, Paths};
use super::process;
use crate::browser::exclusive::HELD_ENV;
use crate::execution::TilingMode;
use crate::ids::{PaneId, WorkspaceId};

pub trait EnvSource {
    fn var(&self, key: &str) -> Option<String>;
    fn var_os(&self, key: &str) -> Option<OsString>;
    fn current_dir(&self) -> Option<PathBuf>;
    fn current_exe(&self) -> Option<PathBuf>;
    fn temp_dir(&self) -> PathBuf;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl EnvSource for ProcessEnv {
    fn var(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }

    fn var_os(&self, key: &str) -> Option<OsString> {
        std::env::var_os(key)
    }

    fn current_dir(&self) -> Option<PathBuf> {
        std::env::current_dir().ok()
    }

    fn current_exe(&self) -> Option<PathBuf> {
        std::env::current_exe().ok()
    }

    fn temp_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }
}

#[derive(Debug, Clone, Default)]
pub struct MapEnv {
    pub vars: BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    pub temp: Option<PathBuf>,
}

impl MapEnv {
    pub fn new(cwd: impl Into<PathBuf>) -> Self {
        MapEnv {
            cwd: Some(cwd.into()),
            ..MapEnv::default()
        }
    }

    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.vars.insert(key.to_string(), value.to_string());
        self
    }
}

impl EnvSource for MapEnv {
    fn var(&self, key: &str) -> Option<String> {
        self.vars.get(key).cloned()
    }

    fn var_os(&self, key: &str) -> Option<OsString> {
        self.vars.get(key).map(OsString::from)
    }

    fn current_dir(&self) -> Option<PathBuf> {
        self.cwd.clone()
    }

    fn current_exe(&self) -> Option<PathBuf> {
        self.exe.clone()
    }

    fn temp_dir(&self) -> PathBuf {
        self.temp
            .clone()
            .or_else(|| self.vars.get("TMPDIR").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/tmp"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HerdrEnv {
    pub backend: Backend,
    pub workspace: Option<WorkspaceId>,
    pub pane: Option<PaneId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bins {
    pub roster_override: Option<PathBuf>,
    pub current_exe: Option<PathBuf>,
    pub installed_horch: Option<PathBuf>,
    pub horch_exe: PathBuf,
    pub harness: HarnessBins,
    pub overrides: BinOverrides,
    pub chrome: Option<PathBuf>,
    pub gh: PathBuf,
    pub node: PathBuf,
    pub complexity_cli: Option<PathBuf>,
    pub gdcomplexity_cli: Option<PathBuf>,
    pub code_sweep_dir: Option<PathBuf>,
}

impl Bins {
    fn from_env(env: &dyn EnvSource, inherited: &Inherited) -> Bins {
        let tool =
            |key: &str, name: &str| nonempty_path(env, key).unwrap_or_else(|| PathBuf::from(name));
        let overrides = BinOverrides::from_env(env);
        let current_exe = env.current_exe();
        Bins {
            roster_override: nonempty_path(env, "HORCH_TEAMMATES_DIR"),
            installed_horch: process::which(
                inherited.path.as_deref(),
                inherited.pathext.as_deref(),
                "horch",
            ),
            horch_exe: horch_exe(current_exe.as_deref(), inherited),
            harness: HarnessBins::resolve(
                &overrides,
                inherited.path.as_deref(),
                inherited.pathext.as_deref(),
            ),
            current_exe,
            overrides,
            chrome: nonempty_path(env, "HORCH_BROWSER_CHROME"),
            gh: tool("HORCH_GH_BIN", "gh"),
            node: tool("HORCH_NODE_BIN", "node"),
            complexity_cli: nonempty_path(env, "HORCH_COMPLEXITY_CLI"),
            gdcomplexity_cli: nonempty_path(env, "HORCH_GDCOMPLEXITY_CLI"),
            code_sweep_dir: nonempty_path(env, "HORCH_CODE_SWEEP_DIR"),
        }
    }

    pub fn exe(&self) -> Result<PathBuf> {
        self.current_exe
            .clone()
            .context("locating the horch binary")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub now: Option<DateTime<Utc>>,
    pub test_mail_clock_file: Option<PathBuf>,
    pub test_channel_send_timeout: Option<Duration>,
    pub now_unparsable: Option<String>,
    pub tiling: TilingMode,
    pub balance_override: Option<String>,
    pub quota_file: Option<PathBuf>,
    pub machine_file: Option<PathBuf>,
    pub probe_timeout: Option<Duration>,
    pub local_probe_timeout: Option<Duration>,
    pub tell_grace: Option<Duration>,
    pub spawn_wait: Option<Duration>,
    pub ledger_wait: Option<Duration>,
    pub no_update: bool,
    pub no_self_check: bool,
    pub update_timeout: Duration,
    pub update_cooldown_days: u32,
    pub faults: Faults,
    pub browser: BrowserSettings,
    pub telemetry_port: Option<u16>,
    pub browser_bin: Option<PathBuf>,
    pub invoked_by: Option<String>,
    pub run_id: Option<String>,
    pub auto_merge: bool,
    pub merge_method: Option<String>,
    pub wakes_off: bool,
    pub watchdog_off: bool,
    pub heartbeat_secs: Option<String>,
    pub stop_grace: Option<Duration>,
    pub claim_target: Option<String>,
    pub verify: Option<String>,
    pub orchestrator_respawn: Option<String>,
    pub self_updated: bool,
    pub self_update_dir: Option<PathBuf>,
    pub release_api: Option<String>,
    pub npm_registry: Option<String>,
    pub tz_offset: FixedOffset,
    pub hook_skip: bool,
}

impl Settings {
    fn from_env(env: &dyn EnvSource) -> Result<Settings> {
        let nonempty = |key: &str| env.var(key).filter(|s| !s.is_empty());
        let millis = |key: &str| {
            nonempty(key)
                .and_then(|ms| ms.parse::<u64>().ok())
                .map(Duration::from_millis)
        };
        let is_1 = |key: &str| env.var(key).as_deref() == Some("1");
        let raw_now = env.var("HORCH_NOW").filter(|s| !s.trim().is_empty());
        let now = raw_now.as_deref().and_then(crate::clock::parse);
        Ok(Settings {
            now_unparsable: raw_now.filter(|_| now.is_none()),
            now,
            test_mail_clock_file: nonempty_path(env, "HORCH_TEST_MAIL_CLOCK_FILE"),
            test_channel_send_timeout: millis("HORCH_TEST_CHANNEL_SEND_TIMEOUT_MS"),
            tiling: tiling(env.var("HORCH_TILE").as_deref()),
            balance_override: env.var("HORCH_BALANCE"),
            quota_file: nonempty_path(env, "HORCH_QUOTA_FILE"),
            machine_file: nonempty_path(env, "HORCH_MACHINE_FILE"),
            probe_timeout: millis("HORCH_PROBE_TIMEOUT_MS"),
            local_probe_timeout: millis("HORCH_LOCAL_PROBE_TIMEOUT_MS"),
            tell_grace: millis("HORCH_TELL_GRACE_MS"),
            spawn_wait: millis("HORCH_SPAWN_WAIT_MS"),
            ledger_wait: None,
            no_update: is_1("HORCH_NO_UPDATE"),
            no_self_check: is_1("HORCH_NO_SELF_CHECK"),
            update_timeout: millis("HORCH_UPDATE_TIMEOUT_MS").unwrap_or(DEFAULT_UPDATE_TIMEOUT),
            update_cooldown_days: nonempty("HORCH_UPDATE_COOLDOWN_DAYS")
                .and_then(|days| days.trim().parse::<u32>().ok())
                .unwrap_or(crate::harness::cooldown::DEFAULT_DAYS),
            faults: Faults::parse(env.var("HORCH_FAULT").as_deref()),
            browser: BrowserSettings::from_env(env),
            telemetry_port: nonempty("HORCH_TELEMETRY_PORT")
                .and_then(|port| port.parse::<u16>().ok()),
            browser_bin: nonempty_path(env, "HORCH_BROWSER_BIN"),
            invoked_by: nonempty("HORCH_INVOKED_BY"),
            run_id: nonempty("HORCH_RUN_ID"),
            auto_merge: matches!(env.var("HORCH_AUTO_MERGE").as_deref(), Some("1" | "true")),
            merge_method: nonempty("HORCH_MERGE_METHOD"),
            wakes_off: is_1("HORCH_NO_WAKE"),
            watchdog_off: is_1("HORCH_NO_WATCHDOG"),
            heartbeat_secs: env.var("HORCH_HEARTBEAT_SECS"),
            stop_grace: millis("HORCH_STOP_GRACE_MS"),
            claim_target: env
                .var("HORCH_CLAIM_TARGET")
                .filter(|target| !target.trim().is_empty()),
            verify: env.var(crate::taskledger::model::VERIFY_ENV),
            orchestrator_respawn: env.var(crate::taskledger::orchestrator::RESPAWN_ENV),
            self_updated: env.var_os("HORCH_SELF_UPDATED").is_some(),
            self_update_dir: nonempty_path(env, "HORCH_SELF_UPDATE_DIR"),
            release_api: nonempty("HORCH_RELEASE_API"),
            npm_registry: nonempty("HORCH_NPM_REGISTRY"),
            tz_offset: match nonempty("HORCH_TZ_OFFSET") {
                Some(raw) => tz_offset(&raw).with_context(|| format!("HORCH_TZ_OFFSET={raw:?}"))?,
                None => *crate::clock::local::in_local_zone(Utc::now()).offset(),
            },
            hook_skip: is_1("HORCH_HOOK_SKIP"),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserSettings {
    pub idle_timeout: Duration,
    pub poll: Duration,
    pub guard_limit: usize,
    pub mcp_npx: Option<PathBuf>,
    pub exclusive_held: bool,
}

impl BrowserSettings {
    fn from_env(env: &dyn EnvSource) -> BrowserSettings {
        let number = |key: &str| env.var(key).and_then(|v| v.trim().parse::<u64>().ok());
        BrowserSettings {
            idle_timeout: Duration::from_secs(
                number("HORCH_BROWSER_IDLE_TIMEOUT_SECS").unwrap_or(600),
            ),
            poll: Duration::from_millis(number("HORCH_BROWSER_POLL_MS").unwrap_or(15_000)),
            guard_limit: number("HORCH_BROWSER_GUARD_LIMIT")
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(3),
            mcp_npx: nonempty_path(env, "HORCH_BROWSER_MCP_NPX"),
            exclusive_held: env.var_os(HELD_ENV).is_some_and(|value| value == "1"),
        }
    }
}

pub(crate) const DEFAULT_UPDATE_TIMEOUT: Duration = Duration::from_millis(180_000);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inherited {
    pub home_var: Option<OsString>,
    pub path: Option<OsString>,
    pub claude_base_url_host: Option<String>,
    pub pathext: Option<String>,
    pub blender_path: Option<OsString>,
    pub godot_path: Option<OsString>,
    pub godot_mono_path: Option<OsString>,
    pub opencode_config_content: Option<String>,
    pub codex_home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub claude_code_effort_level: Option<String>,
    pub pi_agent_dir: Option<PathBuf>,
    pub pi_session_dir: Option<PathBuf>,
    pub opencode_db: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub hostname: Option<String>,
    pub herdr_session: Option<String>,
    pub herdr_socket_path: Option<PathBuf>,
    pub hc_terminal_socket: Option<PathBuf>,
    pub herdr_app_home: Option<PathBuf>,
    pub herdr_config_path: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub opencode_disable_external_skills: Option<String>,
    pub rlm_max_depth: Option<String>,
    pub claude_code_auto_compact_window: Option<String>,
    pub prime_agent_dir: Option<PathBuf>,
    pub shell: Option<String>,
    pub present_env_keys: BTreeSet<String>,
}

pub(crate) const DEFAULT_ENV_YIELD: [&str; 2] =
    ["OPENCODE_DISABLE_EXTERNAL_SKILLS", "RLM_MAX_DEPTH"];

impl Inherited {
    pub fn has_env_key(&self, key: &str) -> bool {
        self.present_env_keys.contains(key)
    }

    pub fn operator_env(&self, key: &str) -> Option<&str> {
        match key {
            "OPENCODE_DISABLE_EXTERNAL_SKILLS" => self.opencode_disable_external_skills.as_deref(),
            "RLM_MAX_DEPTH" => self.rlm_max_depth.as_deref(),
            _ => None,
        }
    }

    pub fn from_env(env: &dyn EnvSource) -> Inherited {
        let nonempty = |key: &str| env.var(key).filter(|s| !s.is_empty());
        let home = super::paths::home_dir(env);
        let pi_agent_dir = nonempty_path(env, "PI_CODING_AGENT_DIR");
        let present_env_keys = present_pi_key_vars(env, &home, pi_agent_dir.as_deref());
        Inherited {
            home_var: env.var_os("HOME"),
            path: env.var_os("PATH"),
            claude_base_url_host: nonempty("ANTHROPIC_BASE_URL").map(|url| base_url_host(&url)),
            pathext: env.var("PATHEXT"),
            shell: env.var("SHELL"),
            blender_path: env.var_os("BLENDER_PATH").filter(|p| !p.is_empty()),
            godot_path: env.var_os("GODOT_PATH").filter(|p| !p.is_empty()),
            godot_mono_path: env.var_os("GODOT_MONO_PATH").filter(|p| !p.is_empty()),
            opencode_config_content: env.var("OPENCODE_CONFIG_CONTENT"),
            codex_home: nonempty_path(env, "CODEX_HOME"),
            claude_config_dir: nonempty_path(env, "CLAUDE_CONFIG_DIR"),
            claude_code_effort_level: env.var("CLAUDE_CODE_EFFORT_LEVEL"),
            pi_agent_dir,
            pi_session_dir: nonempty_path(env, "PI_CODING_AGENT_SESSION_DIR"),
            opencode_db: nonempty_path(env, "HORCH_OPENCODE_DB"),
            xdg_data_home: nonempty_path(env, "XDG_DATA_HOME"),
            local_app_data: nonempty_path(env, "LOCALAPPDATA"),
            hostname: nonempty("HOSTNAME").or_else(|| nonempty("COMPUTERNAME")),
            herdr_session: nonempty("HERDR_SESSION"),
            herdr_socket_path: nonempty_path(env, "HERDR_SOCKET_PATH"),
            hc_terminal_socket: nonempty_path(env, "HC_TERMINAL_SOCKET"),
            herdr_app_home: nonempty_path(env, "HERDR_APP_HOME"),
            herdr_config_path: nonempty_path(env, "HERDR_CONFIG_PATH"),
            app_data: nonempty_path(env, "APPDATA"),
            opencode_disable_external_skills: env.var("OPENCODE_DISABLE_EXTERNAL_SKILLS"),
            rlm_max_depth: env.var("RLM_MAX_DEPTH"),
            claude_code_auto_compact_window: env.var("CLAUDE_CODE_AUTO_COMPACT_WINDOW"),
            prime_agent_dir: nonempty_path(env, "PRIME_AGENT_CODING_AGENT_DIR"),
            present_env_keys,
        }
    }
}

fn present_pi_key_vars(
    env: &dyn EnvSource,
    home: &std::path::Path,
    pi_agent_dir: Option<&std::path::Path>,
) -> BTreeSet<String> {
    let dir = crate::harness::pi::agent_dir(home, pi_agent_dir);
    crate::harness::pi::configured_key_env_vars(&dir)
        .into_iter()
        .filter(|key| {
            !crate::harness::launch::FORBIDDEN_ENV.contains(&key.as_str())
                && env.var(key).is_some_and(|v| !v.is_empty())
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerEnv {
    pub role: Option<String>,
    pub teammate: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub record_id: Option<String>,
    pub session_id: Option<String>,
    pub resume: Option<String>,
    pub task: Option<String>,
    pub worker_id: Option<String>,
}

impl WorkerEnv {
    pub fn from_env(env: &dyn EnvSource) -> Option<WorkerEnv> {
        let nonempty = |key: &str| env.var(key).filter(|s| !s.is_empty());
        let w = WorkerEnv {
            role: nonempty("HORCH_ROLE"),
            teammate: nonempty("HORCH_TEAMMATE"),
            agent: nonempty("HORCH_AGENT"),
            model: nonempty("HORCH_MODEL"),
            record_id: nonempty("HORCH_RECORD_ID"),
            session_id: nonempty("HORCH_SESSION_ID"),
            resume: nonempty("HORCH_RESUME"),
            task: nonempty("HORCH_TASK"),
            worker_id: nonempty("HORCH_WORKER_ID"),
        };
        (w != WorkerEnv::default()).then_some(w)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeContext {
    pub paths: Paths,
    pub herdr: HerdrEnv,
    pub bins: Bins,
    pub settings: Settings,
    pub inherited: Inherited,
    pub worker: Option<WorkerEnv>,
    pub report_socket: Option<PathBuf>,
    pub broker_socket: Option<PathBuf>,
    pub broker_parent: Option<PathBuf>,
}

impl RuntimeContext {
    pub fn in_workspace(&self, workspace: Option<WorkspaceId>) -> RuntimeContext {
        let mut ctx = self.clone();
        ctx.herdr.workspace = workspace;
        ctx
    }

    pub fn from_env(env: &dyn EnvSource) -> Result<RuntimeContext> {
        let nonempty = |key: &str| env.var(key).filter(|s| !s.is_empty());
        let inherited = Inherited::from_env(env);

        let herdr_pane = nonempty("HERDR_PANE_ID");
        let hc_terminal = nonempty("HC_TERMINAL_ID");
        let explicit = nonempty("HORCH_BACKEND");
        let backend = super::backend::resolve(
            explicit.as_deref(),
            herdr_pane.is_some(),
            hc_terminal.is_some(),
        )?;
        let (pane_raw, pane_var) = match backend {
            Backend::Herdr => (herdr_pane, "HERDR_PANE_ID"),
            Backend::Hc => (hc_terminal, "HC_TERMINAL_ID"),
        };

        let herdr = HerdrEnv {
            backend,
            workspace: nonempty("HORCH_WORKSPACE_ID")
                .map(WorkspaceId::new)
                .transpose()
                .context("HORCH_WORKSPACE_ID")?,
            pane: pane_raw.map(PaneId::new).transpose().context(pane_var)?,
        };

        Ok(RuntimeContext {
            paths: Paths::from_env(env),
            herdr,
            bins: Bins::from_env(env, &inherited),
            settings: Settings::from_env(env)?,
            inherited,
            worker: WorkerEnv::from_env(env),
            report_socket: nonempty_path(env, crate::messaging::report::ENV),
            broker_socket: nonempty_path(env, crate::messaging::broker::ENV),
            broker_parent: nonempty_path(env, crate::messaging::broker::PARENT_ENV),
        })
    }

    pub(crate) fn apply_overrides(&mut self, overrides: &BinOverrides) {
        self.bins.overrides.merge(overrides);
        self.refresh_bins();
    }

    pub(crate) fn refresh_bins(&mut self) {
        self.bins.harness = HarnessBins::resolve(
            &self.bins.overrides,
            self.inherited.path.as_deref(),
            self.inherited.pathext.as_deref(),
        );
    }

    pub fn prepend_own_dir_to_path(&mut self) -> Option<OsString> {
        let exe = self.bins.current_exe.as_deref()?;
        let next = process::path_with_own_dir(exe, self.inherited.path.as_deref())?;
        self.inherited.path = Some(next.clone());
        self.refresh_bins();
        Some(next)
    }
}

pub(crate) fn tiling(raw: Option<&str>) -> TilingMode {
    match raw.unwrap_or_default() {
        "0" | "false" | "no" | "off" => TilingMode::Disabled,
        _ => TilingMode::Automatic,
    }
}

pub fn tz_offset(raw: &str) -> Result<FixedOffset> {
    let two_digits = |part: &str| {
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<i32>().ok())
            .flatten()
    };
    let (sign, rest) = match raw.strip_prefix('+') {
        Some(rest) => (1, rest),
        None => (-1, raw.strip_prefix('-').unwrap_or_default()),
    };
    let Some((Some(hours), Some(minutes))) = rest
        .split_once(':')
        .map(|(hours, minutes)| (two_digits(hours), two_digits(minutes)))
    else {
        bail!("expected [+-]HH:MM");
    };
    if hours > 23 || minutes > 59 {
        bail!("expected hours 00-23 and minutes 00-59");
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60)).context("offset out of range")
}

fn horch_exe(current_exe: Option<&std::path::Path>, inherited: &Inherited) -> PathBuf {
    let name = format!("horch{}", std::env::consts::EXE_SUFFIX);
    if let Some(sibling) = current_exe
        .and_then(|exe| exe.parent())
        .map(|dir| dir.join(&name))
        .filter(|p| p.is_file())
    {
        return sibling;
    }
    process::which(
        inherited.path.as_deref(),
        inherited.pathext.as_deref(),
        "horch",
    )
    .unwrap_or_else(|| PathBuf::from(name))
}

fn base_url_host(url: &str) -> String {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_env() -> MapEnv {
        let mut env = MapEnv::new("/cwd")
            .with("HOME", "/home/a")
            .with("USERPROFILE", "/home/a")
            .with("PATH", "/nowhere-a2-test")
            .with("HORCH_PROJECT_DIR", "/proj")
            .with("HORCH_STATE_DIR", "/state")
            .with("XDG_DATA_HOME", "/xdg-data")
            .with("TMPDIR", "/tmp-a2")
            .with("HORCH_WORKSPACE_ID", "w7")
            .with("HERDR_PANE_ID", "p_2")
            .with("HORCH_TEAMMATES_DIR", "/roster")
            .with("HORCH_NOW", "2026-09-28T18:00:00Z")
            .with("HORCH_TILE", "off")
            .with("HORCH_BALANCE", "advise")
            .with("HORCH_QUOTA_FILE", "/q.json")
            .with("HORCH_MACHINE_FILE", "/m.json")
            .with("HORCH_PROBE_TIMEOUT_MS", "250")
            .with("HORCH_LOCAL_PROBE_TIMEOUT_MS", "120000")
            .with("HORCH_TELL_GRACE_MS", "0")
            .with("HORCH_TEST_CHANNEL_SEND_TIMEOUT_MS", "100")
            .with("HORCH_SPAWN_WAIT_MS", "1500")
            .with("HORCH_FAULT", "after-append,abort-after-append")
            .with("OPENCODE_CONFIG_CONTENT", "{}")
            .with("CODEX_HOME", "/codex")
            .with("CLAUDE_CONFIG_DIR", "/ccd")
            .with("CLAUDE_CODE_EFFORT_LEVEL", "high")
            .with("PI_CODING_AGENT_SESSION_DIR", "/pi")
            .with("HORCH_OPENCODE_DB", "/oc.db")
            .with("LOCALAPPDATA", "/lad")
            .with("HOSTNAME", "box")
            .with("HERDR_SESSION", "s")
            .with("HORCH_ROLE", "sonnet-1")
            .with("HORCH_TEAMMATE", "sonnet")
            .with("HORCH_AGENT", "claude")
            .with("HORCH_MODEL", "sonnet")
            .with("HORCH_RECORD_ID", "r1")
            .with("HORCH_SESSION_ID", "s1")
            .with("HORCH_RESUME", "0")
            .with("HORCH_TASK", "t");
        env.exe = Some("/opt/horch/bin/horch".into());
        for key in BinOverrides::VARS {
            env = env.with(key, &format!("/fake/{key}"));
        }
        env
    }

    #[test]
    fn arc_05_context_from_map_env_paths_and_herdr() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        assert_eq!(ctx.paths.cwd, Some(PathBuf::from("/cwd")));
        assert_eq!(ctx.paths.project_dir, Some(PathBuf::from("/proj")));
        assert_eq!(ctx.paths.state_root, PathBuf::from("/state"));
        assert_eq!(ctx.paths.state_override, Some(PathBuf::from("/state")));
        assert_eq!(ctx.paths.data_root, PathBuf::from("/xdg-data/horch"));
        assert_eq!(ctx.paths.temp_root, PathBuf::from("/tmp-a2"));
        assert_eq!(ctx.paths.home, PathBuf::from("/home/a"));

        assert_eq!(ctx.herdr.workspace.as_ref().unwrap().as_str(), "w7");
        assert_eq!(ctx.herdr.pane.as_ref().unwrap().as_str(), "p_2");
    }

    #[test]
    fn arc_05_context_from_map_env() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        assert_eq!(ctx.bins.roster_override, Some(PathBuf::from("/roster")));
        assert_eq!(
            ctx.bins.current_exe,
            Some(PathBuf::from("/opt/horch/bin/horch"))
        );
        assert_eq!(
            ctx.bins.harness.claude,
            PathBuf::from("/fake/HORCH_CLAUDE_BIN")
        );
        assert_eq!(ctx.bins.harness.git, PathBuf::from("/fake/HORCH_GIT_BIN"));
        assert_eq!(
            ctx.bins.harness.sqlite3,
            PathBuf::from("/fake/HORCH_SQLITE3_BIN")
        );
        assert_eq!(ctx.bins.harness.hc, PathBuf::from("/fake/HORCH_HC_BIN"));
        assert_eq!(
            ctx.bins.harness.herdr_app,
            PathBuf::from("/fake/HORCH_HERDR_APP_BIN")
        );
        assert_eq!(ctx.bins.overrides.env_pairs().len(), 12);
    }

    #[test]
    fn arc_05_context_from_map_env_settings() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        let s = &ctx.settings;
        assert_eq!(s.now, crate::clock::parse("2026-09-28T18:00:00Z"));
        assert_eq!(s.now_unparsable, None);
        assert_eq!(s.tiling, TilingMode::Disabled);
        assert_eq!(s.balance_override.as_deref(), Some("advise"));
        assert_eq!(s.quota_file, Some(PathBuf::from("/q.json")));
        assert_eq!(s.machine_file, Some(PathBuf::from("/m.json")));
        assert_eq!(s.probe_timeout, Some(Duration::from_millis(250)));
        assert_eq!(s.local_probe_timeout, Some(Duration::from_secs(120)));
        assert_eq!(s.tell_grace, Some(Duration::ZERO));
        assert_eq!(
            s.test_channel_send_timeout,
            Some(Duration::from_millis(100))
        );
        assert_eq!(s.spawn_wait, Some(Duration::from_millis(1500)));
        assert!(s.faults.has("after-append") && s.faults.has("abort-after-append"));
    }

    #[test]
    fn arc_05_context_from_map_env_inherited() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        let i = &ctx.inherited;
        assert_eq!(i.home_var, Some(OsString::from("/home/a")));
        assert_eq!(i.opencode_config_content.as_deref(), Some("{}"));
        assert_eq!(i.codex_home, Some(PathBuf::from("/codex")));
        assert_eq!(i.claude_config_dir, Some(PathBuf::from("/ccd")));
        assert_eq!(i.claude_code_effort_level.as_deref(), Some("high"));
        assert_eq!(i.pi_session_dir, Some(PathBuf::from("/pi")));
        assert_eq!(i.opencode_db, Some(PathBuf::from("/oc.db")));
        assert_eq!(i.local_app_data, Some(PathBuf::from("/lad")));
        assert_eq!(i.hostname.as_deref(), Some("box"));
        assert_eq!(i.herdr_session.as_deref(), Some("s"));
    }

    #[test]
    fn arc_05_context_from_map_env_worker() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        let w = ctx.worker.as_ref().unwrap();
        assert_eq!(w.role.as_deref(), Some("sonnet-1"));
        assert_eq!(w.record_id.as_deref(), Some("r1"));
        assert_eq!(w.task.as_deref(), Some("t"));
    }

    #[test]
    fn arc_05_context_from_map_env_defaults() {
        let ctx = RuntimeContext::from_env(&MapEnv::default()).unwrap();
        assert_eq!(ctx.paths.cwd, None);
        assert_eq!(ctx.paths.project_dir, None);
        assert_eq!(ctx.paths.home, PathBuf::from("."));
        assert_eq!(ctx.paths.state_root, PathBuf::from("./.local/state/horch"));
        assert_eq!(ctx.paths.state_override, None);
        assert_eq!(ctx.paths.data_root, PathBuf::from("./.local/share/horch"));
        assert_eq!(ctx.paths.temp_root, PathBuf::from("/tmp"));
        assert_eq!(ctx.herdr, HerdrEnv::default());
        assert_eq!(ctx.bins.roster_override, None);
        assert_eq!(ctx.bins.current_exe, None);
        assert!(ctx.bins.overrides.is_empty());
        assert_eq!(ctx.bins.harness.claude, PathBuf::from("claude"));
        assert_eq!(ctx.bins.harness.codex, PathBuf::from("codex"));
        assert_eq!(ctx.settings.now, None);
        assert_eq!(ctx.settings.tiling, TilingMode::Automatic);
        assert_eq!(ctx.settings.probe_timeout, None);
        assert_eq!(ctx.settings.local_probe_timeout, None);
        assert_eq!(ctx.settings.tell_grace, None);
        assert_eq!(ctx.settings.spawn_wait, None);
        assert!(ctx.settings.faults.is_empty());
        assert_eq!(ctx.inherited, Inherited::default());
        assert_eq!(ctx.worker, None);
    }

    #[test]
    fn empty_values_count_as_unset() {
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/cwd")
                .with("HORCH_WORKSPACE_ID", "")
                .with("HERDR_PANE_ID", "")
                .with("HORCH_STATE_DIR", "")
                .with("HORCH_PROJECT_DIR", "")
                .with("HORCH_CLAUDE_BIN", "")
                .with("HORCH_ROLE", ""),
        )
        .unwrap();
        assert_eq!(ctx.herdr, HerdrEnv::default());
        assert_eq!(ctx.paths.state_override, None);
        assert_eq!(ctx.paths.project_dir, Some(PathBuf::from("/cwd")));
        assert!(ctx.bins.overrides.is_empty());
        assert_eq!(ctx.worker, None);
    }

    #[test]
    fn arc_34_update_settings_read_both_variables_and_the_default() {
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with("HORCH_NO_UPDATE", "1")
                .with("HORCH_UPDATE_TIMEOUT_MS", "5000"),
        )
        .unwrap();
        assert!(ctx.settings.no_update);
        assert_eq!(ctx.settings.update_timeout, Duration::from_millis(5000));

        let ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        assert!(!ctx.settings.no_update);
        assert_eq!(ctx.settings.update_timeout, Duration::from_millis(180_000));
        assert_eq!(ctx.settings.update_timeout, DEFAULT_UPDATE_TIMEOUT);

        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with("HORCH_NO_UPDATE", "0")
                .with("HORCH_UPDATE_TIMEOUT_MS", "soon"),
        )
        .unwrap();
        assert!(!ctx.settings.no_update);
        assert_eq!(ctx.settings.update_timeout, DEFAULT_UPDATE_TIMEOUT);
    }

    #[test]
    fn arc_36_the_cooldown_reads_its_variable_and_the_default() {
        let days = |value: Option<&str>| {
            let mut env = MapEnv::new("/");
            if let Some(v) = value {
                env = env.with("HORCH_UPDATE_COOLDOWN_DAYS", v);
            }
            RuntimeContext::from_env(&env)
                .unwrap()
                .settings
                .update_cooldown_days
        };
        assert_eq!(days(None), 7);
        assert_eq!(days(Some("14")), 14);
        assert_eq!(days(Some("0")), 0);
        assert_eq!(days(Some("")), 7);
        assert_eq!(days(Some("-1")), 7);
        assert_eq!(days(Some("a week")), 7);
    }

    #[test]
    fn the_telemetry_ui_settings_read_their_variables() {
        let read = |port: &str, browser: &str, by: &str| {
            let env = MapEnv::new("/")
                .with("HORCH_TELEMETRY_PORT", port)
                .with("HORCH_BROWSER_BIN", browser)
                .with("HORCH_INVOKED_BY", by);
            let s = RuntimeContext::from_env(&env).unwrap().settings;
            (s.telemetry_port, s.browser_bin, s.invoked_by)
        };
        assert_eq!(
            read("4690", "/bin/fake-browser", "horch"),
            (
                Some(4690),
                Some(PathBuf::from("/bin/fake-browser")),
                Some("horch".to_string())
            )
        );
        assert_eq!(read("0", "", "").0, Some(0));
        for bad in ["", "soon", "-1", "65536"] {
            assert_eq!(read(bad, "", ""), (None, None, None), "{bad:?}");
        }
        let unset = RuntimeContext::from_env(&MapEnv::new("/"))
            .unwrap()
            .settings;
        assert_eq!(unset.telemetry_port, None);
        assert_eq!(unset.browser_bin, None);
        assert_eq!(unset.invoked_by, None);
    }

    #[test]
    fn auto_merge_is_on_only_for_1_and_true() {
        let read = |value: Option<&str>| {
            let env = match value {
                Some(v) => MapEnv::new("/").with("HORCH_AUTO_MERGE", v),
                None => MapEnv::new("/"),
            };
            RuntimeContext::from_env(&env).unwrap().settings.auto_merge
        };
        for on in ["1", "true"] {
            assert!(read(Some(on)), "{on:?}");
        }
        for off in [None, Some(""), Some("0"), Some("false"), Some("maybe")] {
            assert!(!read(off), "{off:?}");
        }
    }

    #[test]
    fn the_merge_method_and_the_run_id_count_as_unset_when_empty() {
        let read = |method: &str, run: &str| {
            let env = MapEnv::new("/")
                .with("HORCH_MERGE_METHOD", method)
                .with("HORCH_RUN_ID", run);
            let s = RuntimeContext::from_env(&env).unwrap().settings;
            (s.merge_method, s.run_id)
        };
        assert_eq!(
            read("rebase", "run-7"),
            (Some("rebase".to_string()), Some("run-7".to_string()))
        );
        assert_eq!(read("", ""), (None, None));
    }

    fn command_env() -> MapEnv {
        MapEnv::new("/")
            .with("HORCH_RUN_ID", "run-7")
            .with("HORCH_NO_WAKE", "1")
            .with("HORCH_NO_WATCHDOG", "1")
            .with("HORCH_HEARTBEAT_SECS", "45")
            .with("HORCH_STOP_GRACE_MS", "2500")
            .with("HORCH_CLAIM_TARGET", "T-9")
            .with("HORCH_VERIFY", "minimal")
            .with("HORCH_ORCHESTRATOR_RESPAWN", "demo:2")
            .with("HORCH_SELF_UPDATED", "1")
            .with("HORCH_SELF_UPDATE_DIR", "/update")
            .with("HORCH_RELEASE_API", "http://release")
            .with("HORCH_NPM_REGISTRY", "http://npm")
    }

    fn settings_of(env: &MapEnv) -> Settings {
        RuntimeContext::from_env(env).unwrap().settings
    }

    #[test]
    fn the_command_settings_read_their_variables() {
        let s = settings_of(&command_env());
        assert!(s.wakes_off && s.watchdog_off && s.self_updated);
        assert_eq!(s.run_id.as_deref(), Some("run-7"));
        assert_eq!(s.heartbeat_secs.as_deref(), Some("45"));
        assert_eq!(s.stop_grace, Some(Duration::from_millis(2500)));
        assert_eq!(s.claim_target.as_deref(), Some("T-9"));
        assert_eq!(s.verify.as_deref(), Some("minimal"));
        assert_eq!(s.orchestrator_respawn.as_deref(), Some("demo:2"));
        assert_eq!(s.self_update_dir, Some(PathBuf::from("/update")));
        assert_eq!(s.release_api.as_deref(), Some("http://release"));
        assert_eq!(s.npm_registry.as_deref(), Some("http://npm"));
    }

    #[test]
    fn a_blank_command_setting_counts_as_unset_except_where_the_command_judges_it() {
        let mut env = command_env();
        for value in env.vars.values_mut() {
            value.clear();
        }
        let s = settings_of(&env.with("HORCH_CLAIM_TARGET", " "));
        assert!(!s.wakes_off && !s.watchdog_off);
        assert_eq!(s.stop_grace, None);
        assert_eq!((s.run_id, s.claim_target), (None, None));
        assert_eq!(s.self_update_dir, None);
        assert_eq!((s.release_api, s.npm_registry), (None, None));
        assert!(s.self_updated, "any value marks the restarted horch");
        assert_eq!(s.verify.as_deref(), Some(""), "a child gets it unchanged");
    }

    #[test]
    fn only_1_switches_wakes_and_the_watchdog_off() {
        let s = settings_of(
            &MapEnv::new("/")
                .with("HORCH_NO_WAKE", "0")
                .with("HORCH_NO_WATCHDOG", "true"),
        );
        assert!(!s.wakes_off && !s.watchdog_off);
    }

    #[test]
    fn a_context_for_another_workspace_keeps_the_settings() {
        let ctx = RuntimeContext::from_env(&command_env()).unwrap();
        let other = ctx.in_workspace(Some(WorkspaceId::new("w8").unwrap()));
        assert_ne!(other.herdr, ctx.herdr);
        assert_eq!(other.settings, ctx.settings);
    }

    #[test]
    fn the_finish_tools_and_the_herdr_config_read_their_variables() {
        let env = MapEnv::new("/")
            .with("HORCH_GH_BIN", "/t/gh")
            .with("HORCH_NODE_BIN", "/t/node")
            .with("HORCH_COMPLEXITY_CLI", "/t/index.js")
            .with("HORCH_GDCOMPLEXITY_CLI", "/t/gd.py")
            .with("HORCH_CODE_SWEEP_DIR", "/t/sweep")
            .with("HERDR_CONFIG_PATH", "/t/config.toml")
            .with("APPDATA", "/t/roaming");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        assert_eq!(ctx.bins.gh, PathBuf::from("/t/gh"));
        assert_eq!(ctx.bins.node, PathBuf::from("/t/node"));
        assert_eq!(ctx.bins.complexity_cli, Some("/t/index.js".into()));
        assert_eq!(ctx.bins.gdcomplexity_cli, Some("/t/gd.py".into()));
        assert_eq!(ctx.bins.code_sweep_dir, Some("/t/sweep".into()));
        assert_eq!(
            ctx.inherited.herdr_config_path,
            Some("/t/config.toml".into())
        );
        assert_eq!(ctx.inherited.app_data, Some("/t/roaming".into()));

        let plain = RuntimeContext::from_env(&MapEnv::new("/").with("HORCH_GH_BIN", "")).unwrap();
        assert_eq!(plain.bins.gh, PathBuf::from("gh"));
        assert_eq!(plain.bins.node, PathBuf::from("node"));
    }

    #[test]
    fn a_run_id_alone_does_not_make_the_caller_a_worker() {
        let env = MapEnv::new("/").with("HORCH_RUN_ID", "run-7");
        assert_eq!(RuntimeContext::from_env(&env).unwrap().worker, None);
    }

    #[test]
    fn self_check_setting_reads_only_1() {
        let read = |value: Option<&str>| {
            let env = match value {
                Some(v) => MapEnv::new("/").with("HORCH_NO_SELF_CHECK", v),
                None => MapEnv::new("/"),
            };
            RuntimeContext::from_env(&env)
                .unwrap()
                .settings
                .no_self_check
        };
        assert!(read(Some("1")));
        assert!(!read(Some("0")));
        assert!(!read(None));
    }

    #[test]
    fn the_tz_offset_reads_hh_mm_and_defaults_to_the_host_offset() {
        let offset = |value: &str| {
            RuntimeContext::from_env(&MapEnv::new("/").with("HORCH_TZ_OFFSET", value))
                .map(|ctx| ctx.settings.tz_offset)
        };
        assert_eq!(
            offset("-07:00").unwrap(),
            FixedOffset::east_opt(-7 * 3600).unwrap()
        );
        assert_eq!(
            offset("+09:00").unwrap(),
            FixedOffset::east_opt(9 * 3600).unwrap()
        );
        assert_eq!(
            offset("+05:45").unwrap(),
            FixedOffset::east_opt(5 * 3600 + 45 * 60).unwrap()
        );
        let host = *crate::clock::local::in_local_zone(Utc::now()).offset();
        assert_eq!(offset("").unwrap(), host);
        assert_eq!(
            RuntimeContext::from_env(&MapEnv::new("/"))
                .unwrap()
                .settings
                .tz_offset,
            host
        );
        for bad in [
            "+25:00",
            "7",
            "+07:60",
            "07:00",
            "+7:00",
            "+07:00:00",
            "UTC",
        ] {
            let err = offset(bad).unwrap_err();
            assert!(
                format!("{err:#}").contains("HORCH_TZ_OFFSET"),
                "{bad:?}: {err:#}"
            );
        }
    }

    #[test]
    fn hook_skip_reads_only_1() {
        let read = |value: Option<&str>| {
            let env = match value {
                Some(v) => MapEnv::new("/").with("HORCH_HOOK_SKIP", v),
                None => MapEnv::new("/"),
            };
            RuntimeContext::from_env(&env).unwrap().settings.hook_skip
        };
        assert!(read(Some("1")));
        assert!(!read(Some("0")));
        assert!(!read(Some("")));
        assert!(!read(Some("true")));
        assert!(!read(None));
    }

    #[test]
    fn an_unparsable_now_is_kept_for_the_warning() {
        let ctx =
            RuntimeContext::from_env(&MapEnv::new("/").with("HORCH_NOW", "yesterday")).unwrap();
        assert_eq!(ctx.settings.now, None);
        assert_eq!(ctx.settings.now_unparsable.as_deref(), Some("yesterday"));
    }

    #[test]
    fn the_local_probe_timeout_parses_milliseconds_and_ignores_the_rest() {
        for (value, want) in [
            ("7000", Some(Duration::from_secs(7))),
            ("0", Some(Duration::ZERO)),
            ("", None),
            ("5s", None),
            ("-1", None),
        ] {
            let env = MapEnv::new("/").with("HORCH_LOCAL_PROBE_TIMEOUT_MS", value);
            let ctx = RuntimeContext::from_env(&env).unwrap();
            assert_eq!(ctx.settings.local_probe_timeout, want, "{value:?}");
        }
    }

    #[test]
    fn tiling_is_on_unless_the_operator_switches_it_off() {
        for (value, mode) in [
            (Some(""), TilingMode::Automatic),
            (Some("1"), TilingMode::Automatic),
            (Some("yes"), TilingMode::Automatic),
            (Some("0"), TilingMode::Disabled),
            (Some("false"), TilingMode::Disabled),
            (Some("no"), TilingMode::Disabled),
            (Some("off"), TilingMode::Disabled),
            (None, TilingMode::Automatic),
        ] {
            assert_eq!(tiling(value), mode, "HORCH_TILE={value:?}");
        }
    }

    #[test]
    fn prepending_own_dir_changes_only_the_context() {
        let env = MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..MapEnv::new("/").with("PATH", "/usr/bin")
        };
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        let next = ctx.prepend_own_dir_to_path().unwrap();
        assert!(process::on_path_in(
            &next,
            std::path::Path::new("/opt/horch/bin")
        ));
        assert_eq!(ctx.inherited.path, Some(next));
        assert_eq!(ctx.prepend_own_dir_to_path(), None, "already first");
    }
}
