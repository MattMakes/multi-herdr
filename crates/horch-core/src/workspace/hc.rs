use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

use crate::runtime::{Backend, RuntimeContext};
use crate::taskledger::store::assert_no_open_write;
use crate::workspace::exec::output_within;
use crate::workspace::host::Unsupported;
use crate::workspace::model::{
    Direction, Layout, Move, NewWorkspace, Pane, Resize, Tab, Workspace,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HcFailed {
    pub command: String,
    pub kind: String,
    pub message: String,
}

impl HcFailed {
    pub fn is_gone(&self) -> bool {
        matches!(self.kind.as_str(), "not_found" | "finished")
    }

    fn finished(command: String, address: &str) -> Self {
        Self {
            command,
            kind: "finished".into(),
            message: format!("terminal {address} has finished"),
        }
    }

    fn app_unavailable(command: String, message: String) -> Self {
        Self {
            command,
            kind: "herdr_app".into(),
            message,
        }
    }

    fn from_stderr(command: String, stderr: &[u8]) -> Self {
        #[derive(Deserialize)]
        struct ErrEnvelope {
            error: ErrBody,
        }
        #[derive(Deserialize)]
        struct ErrBody {
            kind: Option<String>,
            message: Option<String>,
        }
        let raw = String::from_utf8_lossy(stderr).trim().to_string();
        if let Ok(parsed) = serde_json::from_str::<ErrEnvelope>(&raw) {
            return Self {
                command,
                kind: parsed.error.kind.unwrap_or_else(|| "unknown".into()),
                message: parsed.error.message.unwrap_or(raw),
            };
        }
        Self {
            command,
            kind: "unknown".into(),
            message: raw,
        }
    }
}

impl fmt::Display for HcFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "hc {} failed ({}): {}",
            self.command, self.kind, self.message
        )
    }
}

impl std::error::Error for HcFailed {}

#[derive(Debug, Deserialize)]
struct LsResponse {
    terminals: Vec<LsRow>,
}

#[derive(Debug, Deserialize)]
struct LsRow {
    address: String,
    #[serde(default)]
    state: String,
}

#[derive(Debug, Deserialize)]
struct TerminalStatus {
    app: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TerminalRecord {
    address: String,
    state: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    status: Option<TerminalStatus>,
    #[serde(default)]
    status_ms: Option<i64>,
}

const SPACE_LABEL: &str = "herdr.space";
const TAB_LABEL: &str = "herdr.tab";

fn in_space(workspace_id: &str) -> String {
    format!("{SPACE_LABEL}={workspace_id}")
}

impl TerminalRecord {
    fn into_pane(self, command: &str) -> Result<Pane, HcFailed> {
        if self.state == "finished" {
            return Err(HcFailed::finished(command.to_string(), &self.address));
        }
        Ok(Pane {
            pane_id: self.address,
            workspace_id: self.labels.get(SPACE_LABEL).cloned(),
            tab_id: self.labels.get(TAB_LABEL).cloned(),
            agent_session: None,
            agent: self.status.as_ref().and_then(|s| s.app.clone()),
            agent_status: self.status.and_then(|s| s.state),
            state_change_seq: self.status_ms,
        })
    }
}

#[derive(Debug, Deserialize)]
struct WaitResponse {
    reason: String,
}

#[derive(Debug, Deserialize)]
struct RunResponse {
    address: String,
}

#[derive(Debug, Deserialize)]
struct SpaceNewResponse {
    space: String,
    tab: String,
    terminal: String,
}

#[derive(Debug, Deserialize)]
struct PaneSplitResponse {
    terminal: String,
}

#[derive(Debug, Deserialize)]
struct AppLsResponse {
    spaces: Vec<AppSpace>,
}

#[derive(Debug, Deserialize)]
struct AppSpace {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    tabs: Vec<AppTab>,
}

#[derive(Debug, Deserialize)]
struct AppTab {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    terminals: Vec<AppTerminalRef>,
}

#[derive(Debug, Deserialize)]
struct AppTerminalRef {
    terminal: String,
    pane: String,
}

impl AppSpace {
    fn into_workspace(self) -> Workspace {
        Workspace {
            active_tab_id: self.tabs.into_iter().find(|t| t.active).map(|t| t.id),
            workspace_id: self.id,
            label: self.name,
        }
    }

    fn into_tabs(self) -> Vec<Tab> {
        (1..)
            .zip(self.tabs)
            .map(|(number, tab)| Tab {
                tab_id: tab.id,
                workspace_id: self.id.clone(),
                number,
                label: tab.name,
                pane_count: Some(tab.terminals.len() as i64),
            })
            .collect()
    }
}

fn panes_per_tab(mut panes: Vec<Pane>) -> Vec<(String, i64)> {
    panes.sort_by(|a, b| terminal_order(&a.pane_id).cmp(&terminal_order(&b.pane_id)));
    let tab_ids = panes.into_iter().filter_map(|pane| pane.tab_id);
    let mut counts: Vec<(String, i64)> = Vec::new();
    for tab_id in tab_ids.filter(|id| !id.is_empty()) {
        match counts.iter_mut().find(|(id, _)| *id == tab_id) {
            Some((_, count)) => *count += 1,
            None => counts.push((tab_id, 1)),
        }
    }
    counts
}

fn tabs_by_label(workspace_id: &str, panes: Vec<Pane>) -> Vec<Tab> {
    (1..)
        .zip(panes_per_tab(panes))
        .map(|(number, (tab_id, count))| Tab {
            tab_id,
            workspace_id: workspace_id.to_string(),
            number,
            label: None,
            pane_count: Some(count),
        })
        .collect()
}

fn terminal_order(address: &str) -> (u64, &str) {
    let num = address
        .strip_prefix('t')
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(u64::MAX);
    (num, address)
}

fn missing_hc(err: std::io::Error) -> anyhow::Error {
    not_started(
        err,
        "hc CLI not found on PATH; open the Herdr app or install herdr-core",
    )
}

fn missing_app(err: std::io::Error) -> anyhow::Error {
    not_started(err, "herdr-app CLI not found on PATH; open the Herdr app")
}

fn not_started(err: std::io::Error, when_missing: &'static str) -> anyhow::Error {
    match err.kind() {
        std::io::ErrorKind::NotFound => anyhow!(when_missing),
        _ => anyhow!(err),
    }
}

fn joined<S: AsRef<OsStr>>(args: &[S]) -> String {
    let words: Vec<_> = args.iter().map(|a| a.as_ref().to_string_lossy()).collect();
    words.join(" ")
}

fn hc_stdout<S: AsRef<OsStr>>(args: &[S], out: &Output) -> Result<String> {
    if !out.status.success() {
        return Err(HcFailed::from_stderr(joined(args), &out.stderr).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_reply<T: DeserializeOwned>(cli: &str, stdout: &str) -> Result<T> {
    let reply = stdout.trim();
    serde_json::from_str(reply).with_context(|| format!("could not parse {cli} response: {reply}"))
}

fn app_action(name: &str, params: &serde_json::Value) -> [String; 3] {
    ["do".into(), name.into(), params.to_string()]
}

fn unsupported<T>(call: &'static str) -> Result<T> {
    Err(Unsupported {
        call,
        backend: Backend::Hc,
    }
    .into())
}

#[derive(Debug, Clone)]
pub struct HcApp {
    hc: PathBuf,
    app: PathBuf,
    core_socket: PathBuf,
    app_home: Option<PathBuf>,
    timeout: Option<Duration>,
    deadline: Option<Instant>,
}

impl HcApp {
    pub fn from_context(ctx: &RuntimeContext) -> Self {
        let core_socket = ctx.inherited.hc_terminal_socket.clone().unwrap_or_else(|| {
            ctx.paths
                .default_state_root
                .parent()
                .unwrap_or(ctx.paths.home.as_path())
                .join("herdr-core")
                .join("default")
                .join("default.sock")
        });
        Self {
            hc: ctx.bins.harness.hc.clone(),
            app: ctx.bins.harness.herdr_app.clone(),
            core_socket,
            app_home: ctx.inherited.herdr_app_home.clone(),
            timeout: None,
            deadline: None,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn until(mut self, deadline: Option<Instant>) -> Self {
        self.deadline = deadline;
        self
    }

    fn scoped(&self) -> Self {
        let deadline = match (self.timeout, self.deadline) {
            (Some(t), Some(d)) => Some(Instant::now().checked_add(t).map_or(d, |te| d.min(te))),
            (Some(t), None) => Instant::now().checked_add(t),
            (None, d) => d,
        };
        Self {
            timeout: None,
            deadline,
            ..self.clone()
        }
    }

    fn hc_command<S: AsRef<OsStr>>(&self, args: &[S]) -> Command {
        let mut command = Command::new(&self.hc);
        command.env("HC_TERMINAL_SOCKET", &self.core_socket);
        command.env_remove("HC_TERMINAL_ID");
        command.env_remove("HC_SCOPE");
        command.args(args);
        command
    }

    fn run(&self, mut command: Command) -> std::io::Result<Output> {
        assert_no_open_write("Herdr");
        match (self.timeout, self.deadline) {
            (None, None) => command.output(),
            (Some(timeout), deadline) => output_within(command, timeout, deadline),
            (None, Some(deadline)) => output_within(
                command,
                deadline.saturating_duration_since(Instant::now()),
                Some(deadline),
            ),
        }
    }

    fn hc_output<S: AsRef<OsStr>>(&self, args: &[S]) -> Result<String> {
        let out = self.run(self.hc_command(args)).map_err(missing_hc)?;
        hc_stdout(args, &out)
    }

    fn hc_json<T: DeserializeOwned, S: AsRef<OsStr>>(&self, args: &[S]) -> Result<T> {
        parse_reply("hc", &self.hc_output(args)?)
    }

    fn app_command<S: AsRef<OsStr>>(&self, args: &[S]) -> Command {
        let mut command = Command::new(&self.app);
        command.env("HC_TERMINAL_SOCKET", &self.core_socket);
        if let Some(home) = &self.app_home {
            command.env("HERDR_APP_HOME", home);
        }
        command.args(args);
        command
    }

    fn app_output<S: AsRef<OsStr>>(&self, args: &[S]) -> Result<String> {
        let out = self.run(self.app_command(args)).map_err(missing_app)?;
        if !out.status.success() {
            let message = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let command = format!("herdr-app {}", joined(args));
            return Err(HcFailed::app_unavailable(command, message).into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn app_json<T: DeserializeOwned, S: AsRef<OsStr>>(&self, args: &[S]) -> Result<T> {
        parse_reply("herdr-app", &self.app_output(args)?)
    }

    fn app_spaces(&self) -> Result<Vec<AppSpace>> {
        let app: AppLsResponse = self.app_json(&["ls"])?;
        Ok(app.spaces)
    }

    pub fn server_reachable(&self) -> bool {
        assert_no_open_write("Herdr");
        if !self.core_socket.exists() {
            return false;
        }
        self.hc_command(&["server", "status"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn pane_get(&self, address: &str) -> Result<Pane> {
        let rec: TerminalRecord = self.hc_json(&["get", "--json", address])?;
        rec.into_pane(&format!("get --json {address}"))
            .map_err(Into::into)
    }

    pub fn pane_exists(&self, address: &str) -> bool {
        self.pane_get(address).is_ok()
    }

    pub fn pane_ended(&self, address: &str) -> bool {
        self.pane_get(address).is_err_and(|e| is_gone(&e))
    }

    pub fn pane_list(&self, workspace_id: &str) -> Result<Vec<Pane>> {
        let scoped = self.scoped();
        scoped.panes_not_gone(scoped.live_terminals(workspace_id)?)
    }

    fn panes_not_gone(&self, addresses: Vec<String>) -> Result<Vec<Pane>> {
        let mut panes = Vec::with_capacity(addresses.len());
        for address in addresses {
            match self.pane_get(&address) {
                Ok(pane) => panes.push(pane),
                Err(e) if is_gone(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(panes)
    }

    pub fn pane_read(&self, address: &str, source: &str) -> Result<String> {
        match source {
            "visible" => self.hc_output(&["read", address]),
            "recent" | "recent-unwrapped" => self.hc_output(&["read", address, "--lines", "200"]),
            other => bail!("unknown pane read source '{other}'"),
        }
    }

    pub fn wait_output(&self, address: &str, needle: &str, timeout_ms: u64) -> Result<bool> {
        assert_no_open_write("Herdr");
        let secs = timeout_ms.div_ceil(1000).to_string();
        let args = [
            "wait",
            "--json",
            address,
            "--output",
            needle,
            "--timeout",
            &secs,
        ];
        let out = self.hc_command(&args).output().map_err(missing_hc)?;
        let reply: WaitResponse = parse_reply("hc wait", &hc_stdout(&args, &out)?)?;
        Ok(reply.reason == "output")
    }

    pub fn agent_prompt(&self, address: &str, text: &str) -> Result<()> {
        self.hc_output(&["send", "--json", address, text])?;
        Ok(())
    }

    pub fn pane_run(&self, address: &str, command: &str) -> Result<()> {
        self.hc_output(&["send", "--json", address, command])?;
        Ok(())
    }

    pub fn pane_send_keys(&self, address: &str, keys: &str) -> Result<()> {
        let words: Vec<&str> = keys.split_whitespace().collect();
        if words.is_empty() {
            bail!("no keys given");
        }
        let mut args = Vec::with_capacity(3 + words.len());
        args.extend(["keys", "--json", address]);
        args.extend(words);
        self.hc_output(&args)?;
        Ok(())
    }

    pub fn pane_send_text(&self, _address: &str, _text: &str) -> Result<()> {
        unsupported("pane_send_text")
    }

    pub fn pane_close(&self, address: &str) -> Result<()> {
        let scoped = self.scoped();
        match scoped.hc_output(&["kill", "--json", address]) {
            Err(e) if !has_kind(&e, "finished") => return Err(e),
            _ => {}
        }
        scoped.hc_output(&["rm", address])?;
        Ok(())
    }

    pub fn notification_show(&self, _title: &str, _body: &str) -> Result<()> {
        Ok(())
    }

    pub fn release_agent(
        &self,
        _address: &str,
        _source: &str,
        _agent: &str,
        _seq: u64,
    ) -> Result<()> {
        unsupported("release_agent")
    }

    pub fn integration_status(&self) -> Option<String> {
        None
    }

    pub fn window_open(&self) -> bool {
        self.app_command(&["status"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn workspace_create(
        &self,
        label: &str,
        cwd: Option<&str>,
        focus: bool,
    ) -> Result<NewWorkspace> {
        let mut params = json!({"name": label, "focus": focus});
        if let Some(folder) = cwd {
            params["folder"] = folder.into();
        }
        let created = self
            .scoped()
            .app_json::<SpaceNewResponse, _>(&app_action("space.new", &params));
        match created {
            Ok(space) => Ok(NewWorkspace {
                workspace_id: space.space,
                root_pane_id: space.terminal,
                tab_id: Some(space.tab),
            }),
            Err(e) if self.window_open() => Err(e),
            Err(_) => bail!("the Herdr app window is not open; open Herdr and run this again"),
        }
    }

    pub fn workspace_close(&self, workspace_id: &str) -> Result<()> {
        let scoped = self.scoped();
        let close = app_action(
            "space.close",
            &json!({"id": workspace_id, "confirmed": true}),
        );
        match if_app_available(scoped.app_output(&close))? {
            Some(_) => scoped.remove_finished(workspace_id),
            None => scoped.close_terminals(workspace_id)?,
        }
        Ok(())
    }

    fn remove_finished(&self, workspace_id: &str) {
        let label = in_space(workspace_id);
        let listed = self.hc_json::<LsResponse, _>(&["ls", "--all", "--json", "--label", &label]);
        let rows = listed.map(|l| l.terminals).unwrap_or_default();
        for row in rows.iter().filter(|row| row.state == "finished") {
            let _ = self.hc_output(&["rm", &row.address]);
        }
    }

    fn close_terminals(&self, workspace_id: &str) -> Result<()> {
        for address in self.live_terminals(workspace_id)? {
            match self.pane_close(&address) {
                Err(e) if !is_gone(&e) => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn workspace_list(&self) -> Result<Vec<Workspace>> {
        let scoped = self.scoped();
        match if_app_available(scoped.app_spaces())? {
            Some(spaces) => Ok(spaces.into_iter().map(AppSpace::into_workspace).collect()),
            None => scoped.workspaces_by_label(),
        }
    }

    fn workspaces_by_label(&self) -> Result<Vec<Workspace>> {
        let panes = self.panes_not_gone(self.terminals_with(&[])?)?;
        let ids: BTreeSet<String> = panes.into_iter().filter_map(|p| p.workspace_id).collect();
        Ok(ids
            .into_iter()
            .filter(|id| !id.is_empty())
            .map(|workspace_id| Workspace {
                workspace_id,
                label: None,
                active_tab_id: None,
            })
            .collect())
    }

    pub fn tab_list(&self, workspace_id: &str) -> Result<Vec<Tab>> {
        let scoped = self.scoped();
        let Some(spaces) = if_app_available(scoped.app_spaces())? else {
            return Ok(tabs_by_label(workspace_id, scoped.pane_list(workspace_id)?));
        };
        let space = spaces.into_iter().find(|s| s.id == workspace_id);
        space
            .map(AppSpace::into_tabs)
            .with_context(|| format!("space {workspace_id} not found in herdr-app ls"))
    }

    pub fn pane_split(&self, from: &str, direction: Direction) -> Result<String> {
        let scoped = self.scoped();
        match if_app_available(scoped.split_via_app(from, direction))? {
            Some(terminal) => Ok(terminal),
            None => scoped.run_beside(from),
        }
    }

    fn split_via_app(&self, from: &str, direction: Direction) -> Result<String> {
        let tabs = self.app_spaces()?.into_iter().flat_map(|s| s.tabs);
        let app_pane = tabs
            .flat_map(|t| t.terminals)
            .find(|t| t.terminal == from)
            .map(|t| t.pane)
            .ok_or_else(|| {
                let message = format!("terminal {from} has no app pane");
                HcFailed::app_unavailable("herdr-app ls".into(), message)
            })?;
        let params = json!({"direction": direction.as_str(), "pane": app_pane});
        let split: PaneSplitResponse = self.app_json(&app_action("pane.split", &params))?;
        Ok(split.terminal)
    }

    fn run_beside(&self, from: &str) -> Result<String> {
        let source: TerminalRecord = self.hc_json(&["get", "--json", from])?;
        if source.state == "finished" {
            return Err(HcFailed::finished(format!("get --json {from}"), from).into());
        }
        let labels: Vec<(&str, &str)> = [SPACE_LABEL, TAB_LABEL]
            .into_iter()
            .filter_map(|name| Some((name, source.labels.get(name)?.as_str())))
            .filter(|(_, value)| !value.is_empty())
            .collect();
        let cwd = source.cwd.as_deref().filter(|s| !s.is_empty());
        self.labelled_run(cwd, &labels)
    }

    pub fn tab_new(&self, workspace_id: &str, label: &str, cwd: &str) -> Result<String> {
        let scoped = self.scoped();
        let params = json!({
            "space": workspace_id,
            "name": label,
            "folder": cwd,
            "focus": false,
        });
        match scoped.app_json::<SpaceNewResponse, _>(&app_action("tab.new", &params)) {
            Ok(tab) => Ok(tab.terminal),
            Err(e) if self.window_open() => Err(e),
            Err(_) => scoped.labelled_run(Some(cwd), &[(SPACE_LABEL, workspace_id)]),
        }
    }

    fn labelled_run(&self, cwd: Option<&str>, labels: &[(&str, &str)]) -> Result<String> {
        let mut args: Vec<String> = ["run", "--bg", "--json", "--keep", "--no-parent"]
            .map(String::from)
            .to_vec();
        if let Some(cwd) = cwd {
            args.extend(["--cwd".into(), cwd.into()]);
        }
        for (name, value) in labels {
            args.extend(["--label".into(), format!("{name}={value}")]);
        }
        let ran: RunResponse = self.hc_json(&args)?;
        Ok(ran.address)
    }

    pub fn tab_focus(&self, tab_id: &str) -> Result<()> {
        self.app_output(&app_action("tab.select", &json!({"id": tab_id})))?;
        Ok(())
    }

    pub fn pane_focus_walk(&self, _tab: &str, target: &str) -> Result<bool> {
        let focus = self.app_command(&app_action("pane.focus", &json!({"terminal": target})));
        let out = self.run(focus).map_err(missing_app)?;
        Ok(out.status.success())
    }

    pub fn agent_focus(&self, target: &str) -> Result<()> {
        self.app_output(&app_action("pane.focus", &json!({"terminal": target})))?;
        Ok(())
    }

    pub fn focus_pane(&self, workspace_id: &str, pane_id: &str) -> Result<()> {
        if pane_id.trim().is_empty() {
            bail!("pane id must not be empty");
        }
        if let Ok(pane) = self.pane_get(pane_id) {
            if let Some(tab_id) = pane.tab_id.as_deref().filter(|t| !t.trim().is_empty()) {
                let _ = self.tab_focus(tab_id);
            }
        }
        match self.agent_focus(pane_id) {
            Ok(()) => Ok(()),
            Err(e) if !workspace_id.is_empty() => Err(e.context(format!(
                "could not focus pane {pane_id} in workspace {workspace_id}"
            ))),
            Err(e) => Err(e),
        }
    }

    pub fn pane_layout(&self, _pane: Option<&str>) -> Result<Layout> {
        unsupported("pane_layout")
    }

    pub(crate) fn pane_resize(
        &self,
        _pane: &str,
        _direction: &str,
        _amount: f64,
    ) -> Result<Resize> {
        unsupported("pane_resize")
    }

    pub(crate) fn pane_move(
        &self,
        _pane: &str,
        _tab: &str,
        _direction: Direction,
        _target: Option<&str>,
        _ratio: Option<f64>,
    ) -> Result<Move> {
        unsupported("pane_move")
    }

    pub(crate) fn pane_move_new_tab(&self, _pane: &str, _label: &str) -> Result<Move> {
        unsupported("pane_move_new_tab")
    }
}

const LAYOUT_DOCUMENT: &str = "herdr-app";
const WORKER_LABEL: &str = "horch.worker=1";

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct AppDocument {
    pub version: u64,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Saved {
    Written,
    Conflict,
}

#[derive(Debug, Deserialize)]
struct TerminalSize {
    cols: u64,
    rows: u64,
}

impl HcApp {
    pub(crate) fn layout_document(&self) -> Result<AppDocument> {
        let params = json!({"name": LAYOUT_DOCUMENT});
        let document = self.call_core("doc.get", &params)?;
        serde_json::from_value(document).context("could not parse the layout document")
    }

    pub(crate) fn set_layout_document(&self, document: &AppDocument) -> Result<Saved> {
        let params = json!({
            "name": LAYOUT_DOCUMENT,
            "value": document.value,
            "version": document.version,
        });
        match self.call_core("doc.set", &params) {
            Ok(_) => Ok(Saved::Written),
            Err(e) if has_kind(&e, "conflict") => Ok(Saved::Conflict),
            Err(e) => Err(e),
        }
    }

    pub(crate) fn mark_worker(&self, address: &str) -> Result<()> {
        self.hc_output(&["label", address, WORKER_LABEL])?;
        Ok(())
    }

    pub(crate) fn marked_workers(&self, workspace_id: &str) -> Result<Vec<String>> {
        self.terminals_with(&["--label", &in_space(workspace_id), "--label", WORKER_LABEL])
    }

    pub(crate) fn live_terminals(&self, workspace_id: &str) -> Result<Vec<String>> {
        self.terminals_with(&["--label", &in_space(workspace_id)])
    }

    pub(crate) fn shown_tab(&self) -> Option<String> {
        let spaces = self.app_spaces().ok()?;
        let shown = spaces.into_iter().find(|s| s.active)?;
        shown.into_workspace().active_tab_id
    }

    pub(crate) fn cells(&self, address: &str) -> Option<(u64, u64)> {
        let size: TerminalSize = self.hc_json(&["get", "--json", address]).ok()?;
        Some((size.cols, size.rows))
    }

    fn terminals_with(&self, labels: &[&str]) -> Result<Vec<String>> {
        let args = [&["ls", "--json"], labels].concat();
        let listed: LsResponse = self.hc_json(&args)?;
        Ok(listed
            .terminals
            .into_iter()
            .map(|row| row.address)
            .collect())
    }

    #[cfg(unix)]
    fn call_core(&self, method: &str, params: &serde_json::Value) -> Result<serde_json::Value> {
        assert_no_open_write("Herdr");
        let request = json!({
            "jsonrpc": "2.0", "id": 1, "method": method, "params": params,
        });
        let line = self.exchange_line(&request.to_string())?;
        let reply: CoreReply = serde_json::from_str(&line)
            .with_context(|| format!("could not parse the {method} reply of herdr-core"))?;
        Ok(reply.into_result(method)?)
    }

    #[cfg(unix)]
    fn exchange_line(&self, request: &str) -> Result<String> {
        use std::io::{BufRead, BufReader, Read, Write};

        let mut stream = std::os::unix::net::UnixStream::connect(&self.core_socket)
            .with_context(|| format!("could not reach {}", self.core_socket.display()))?;
        stream.set_read_timeout(Some(CORE_ANSWERS))?;
        stream.set_write_timeout(Some(CORE_ANSWERS))?;
        stream.write_all(format!("{request}\n").as_bytes())?;
        let mut line = String::new();
        BufReader::new(stream.take(CORE_REPLY_CAP)).read_line(&mut line)?;
        Ok(line)
    }

    #[cfg(not(unix))]
    fn call_core(&self, _method: &str, _params: &serde_json::Value) -> Result<serde_json::Value> {
        unsupported("layout_document")
    }
}

#[cfg(unix)]
const CORE_ANSWERS: Duration = Duration::from_secs(5);
#[cfg(unix)]
const CORE_REPLY_CAP: u64 = 4 * 1024 * 1024;

#[cfg(unix)]
#[derive(Debug, Deserialize)]
struct CoreReply {
    result: Option<serde_json::Value>,
    error: Option<CoreError>,
}

#[cfg(unix)]
#[derive(Debug, Deserialize)]
struct CoreError {
    #[serde(default)]
    message: String,
    #[serde(default)]
    data: CoreErrorData,
}

#[cfg(unix)]
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct CoreErrorData {
    kind: String,
}

#[cfg(unix)]
impl CoreReply {
    fn into_result(self, method: &str) -> Result<serde_json::Value, HcFailed> {
        if let Some(result) = self.result {
            return Ok(result);
        }
        let (kind, message) = match self.error {
            Some(error) => (error.data.kind, error.message),
            None => ("unknown".into(), "an empty reply".into()),
        };
        Err(HcFailed {
            command: method.to_string(),
            kind,
            message,
        })
    }
}

fn if_app_available<T>(answer: Result<T>) -> Result<Option<T>> {
    match answer {
        Err(e) if has_kind(&e, "herdr_app") => Ok(None),
        answer => answer.map(Some),
    }
}

fn is_gone(err: &anyhow::Error) -> bool {
    err.downcast_ref::<HcFailed>()
        .is_some_and(HcFailed::is_gone)
}

fn has_kind(err: &anyhow::Error, kind: &str) -> bool {
    err.downcast_ref::<HcFailed>()
        .is_some_and(|failed| failed.kind == kind)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::path::Path;

    use super::*;
    use crate::workspace::model::at_prompt;

    #[cfg(unix)]
    fn hc_app(hc: &Path, app: &Path, core_socket: &Path) -> HcApp {
        let env = crate::runtime::MapEnv::new("/")
            .with("HORCH_HC_BIN", &hc.to_string_lossy())
            .with("HORCH_HERDR_APP_BIN", &app.to_string_lossy())
            .with("HC_TERMINAL_SOCKET", &core_socket.to_string_lossy());
        HcApp::from_context(&RuntimeContext::from_env(&env).unwrap())
    }

    fn parse_terminal(raw: &str) -> Result<Pane, HcFailed> {
        let rec: TerminalRecord = serde_json::from_str(raw).unwrap();
        rec.into_pane("get --json")
    }

    #[cfg(unix)]
    fn hc_script(body: &str) -> (tempfile::TempDir, HcApp) {
        let dir = tempfile::tempdir().unwrap();
        let hc = dir.path().join("hc");
        let app = dir.path().join("herdr-app");
        let sock = dir.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        let warm_guard = "if [ \"$1\" = warm ]; then\n  exit 0\nfi";
        let warm = crate::test_support::write_warmed(
            &hc,
            &format!("#!/bin/sh\n{warm_guard}\n{body}\n"),
            &["warm"],
        );
        assert!(warm.status.success());
        let warm_app = crate::test_support::write_warmed(&app, "#!/bin/sh\nexit 0\n", &["warm"]);
        assert!(warm_app.status.success());
        (dir, hc_app(&hc, &app, &sock))
    }

    #[test]
    fn hcb_05_terminal_maps_to_pane() {
        let raw = r#"{
            "address":"t4",
            "argv":["zsh"],
            "cwd":"/Users/op/proj",
            "foreground":null,
            "keep":true,
            "labels":{"herdr.space":"sp0123456789abcdef0123456789abcdef","herdr.tab":"tb0123456789abcdef0123456789abcdef"},
            "name":null,
            "parent":null,
            "pid":4123,
            "reported":true,
            "state":"live",
            "status":{"app":"claude-code","state":"idle"},
            "status_ms":1795138450594,
            "turn":2
        }"#;
        let pane = parse_terminal(raw).unwrap();
        assert_eq!(pane.pane_id, "t4");
        assert_eq!(
            pane.workspace_id.as_deref(),
            Some("sp0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            pane.tab_id.as_deref(),
            Some("tb0123456789abcdef0123456789abcdef")
        );
        assert_eq!(pane.agent.as_deref(), Some("claude-code"));
        assert_eq!(pane.agent_status.as_deref(), Some("idle"));
        assert_eq!(pane.state_change_seq, Some(1_795_138_450_594));
        assert!(pane.agent_session.is_none());
        assert!(pane.at_prompt());
    }

    #[test]
    fn hcb_05_null_status_is_no_agent() {
        let raw = r#"{
            "address":"t2",
            "state":"live",
            "labels":{"herdr.space":"sp1"},
            "status":null,
            "status_ms":null
        }"#;
        let pane = parse_terminal(raw).unwrap();
        assert_eq!(pane.agent, None);
        assert_eq!(pane.agent_status, None);
        assert_eq!(pane.state_change_seq, None);
        assert!(!pane.at_prompt());
    }

    #[test]
    fn hcb_05_error_status_is_not_at_prompt() {
        let raw = r#"{
            "address":"t3",
            "state":"live",
            "labels":{"herdr.space":"sp1"},
            "status":{"app":"codex","state":"error"},
            "status_ms":500
        }"#;
        let pane = parse_terminal(raw).unwrap();
        assert_eq!(pane.agent.as_deref(), Some("codex"));
        assert_eq!(pane.agent_status.as_deref(), Some("error"));
        assert!(!pane.at_prompt());
        assert!(!at_prompt(Some("error")));
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_finished_terminal_is_gone() {
        let (_dir, hc) = hc_script(
            r#"case "$1 $3" in
"get t1")
  printf '{"address":"t1","state":"finished","labels":{},"status":null,"status_ms":null}\n'
  exit 0;;
"get t9")
  printf '{"error":{"hint":null,"kind":"not_found","message":"no terminal t9"}}\n' >&2
  exit 3;;
esac
exit 1"#,
        );
        let finished = hc.pane_get("t1").unwrap_err();
        let finished_hc = finished.downcast_ref::<HcFailed>().unwrap();
        assert!(finished_hc.is_gone());
        assert!(!hc.pane_exists("t1"));

        let missing = hc.pane_get("t9").unwrap_err();
        let missing_hc = missing.downcast_ref::<HcFailed>().unwrap();
        assert_eq!(missing_hc.kind, "not_found");
        assert!(missing_hc.is_gone());
        assert!(!hc.pane_exists("t9"));
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_pane_list_filters_by_space_label() {
        let (dir, hc) = hc_script(
            r#"d=$(dirname "$0")
echo "$*" >> "$d/calls"
case "$1" in
ls)
  printf '{"hidden_finished":0,"terminals":[{"address":"t1","agent":"zsh","cwd":"/a","name":null,"state":"live","status":"idle","turn":0},{"address":"t2","agent":"zsh","cwd":"/a","name":null,"state":"live","status":null,"turn":0}]}\n';;
get)
  case "$3" in
  t1) printf '{"address":"t1","state":"live","labels":{"herdr.space":"sp7","herdr.tab":"tb1"},"status":{"app":"claude-code","state":"idle"},"status_ms":99}\n';;
  t2) printf '{"address":"t2","state":"finished","labels":{"herdr.space":"sp7","herdr.tab":"tb1"},"status":null,"status_ms":null}\n';;
  esac;;
esac"#,
        );
        let panes = hc.pane_list("sp7").unwrap();
        assert_eq!(panes.len(), 1, "finished row omitted");
        assert_eq!(panes[0].pane_id, "t1");
        assert_eq!(panes[0].workspace_id.as_deref(), Some("sp7"));
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        assert!(
            calls
                .lines()
                .next()
                .unwrap()
                .contains("ls --json --label herdr.space=sp7"),
            "{calls}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_pane_list_is_bounded_as_a_whole() {
        let (_dir, hc) = hc_script(
            r#"case "$1" in
ls)
  printf '{"hidden_finished":0,"terminals":[{"address":"t1"},{"address":"t2"},{"address":"t3"},{"address":"t4"}]}\n';;
get)
  sleep 0.25
  printf '{"address":"%s","state":"live","labels":{"herdr.space":"sp1"},"status":null,"status_ms":null}\n' "$3";;
esac"#,
        );
        let bounded = hc.with_timeout(Duration::from_millis(500));
        let err = bounded.pane_list("sp1").unwrap_err();
        assert!(
            err.chain().any(|c| {
                c.downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::TimedOut)
            }),
            "expected TimedOut, got: {err:#}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_status_ms_is_the_change_counter() {
        let (_dir, hc) = hc_script(
            r#"printf '{"address":"t5","state":"live","labels":{"herdr.space":"sp1"},"status":{"app":"codex","state":"working"},"status_ms":424242}\n'"#,
        );
        let p = hc.pane_get("t5").unwrap();
        assert_eq!(p.state_change_seq, Some(424_242));
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_reachable_does_not_start_a_core() {
        let (dir, hc) = hc_script(
            r#"d=$(dirname "$0")
echo called > "$d/called"
exit 0"#,
        );
        std::fs::remove_file(dir.path().join("default.sock")).unwrap();
        assert!(!hc.server_reachable());
        assert!(
            !dir.path().join("called").exists(),
            "hc must not even be spawned when the socket file is absent"
        );

        std::fs::write(dir.path().join("default.sock"), b"").unwrap();
        assert!(hc.server_reachable());
        assert!(dir.path().join("called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_prompt_is_one_hc_send() {
        let (dir, hc) = hc_script(
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/calls"
printf '{"started":true,"status":"idle","turn":1}\n'"#,
        );
        hc.agent_prompt("t4", "[sonnet-1] DONE: ok").unwrap();
        hc.pane_run("t4", "horch worker").unwrap();
        let calls: Vec<String> = std::fs::read_to_string(dir.path().join("calls"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            calls,
            [
                "send --json t4 [sonnet-1] DONE: ok",
                "send --json t4 horch worker",
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_blocked_terminal_refuses_the_prompt() {
        let (_dir, hc) = hc_script(
            r#"case "$3" in
t1)
  printf '{"error":{"hint":null,"kind":"blocked","message":"terminal t1 is blocked"}}\n' >&2
  exit 9;;
t2)
  printf '{"error":{"hint":null,"kind":"finished","message":"terminal t2 has finished"}}\n' >&2
  exit 11;;
t3)
  printf '{"error":{"hint":null,"kind":"not_found","message":"terminal t3 not found"}}\n' >&2
  exit 3;;
esac"#,
        );
        let blocked = hc.agent_prompt("t1", "hi").unwrap_err();
        let blocked_hc = blocked.downcast_ref::<HcFailed>().unwrap();
        assert_eq!(blocked_hc.kind, "blocked");
        assert!(!blocked_hc.is_gone());

        for gone in ["t2", "t3"] {
            let err = hc.agent_prompt(gone, "hi").unwrap_err();
            assert!(err.downcast_ref::<HcFailed>().unwrap().is_gone(), "{gone}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_keys_pass_through() {
        let (dir, hc) = hc_script(
            r#"d=$(dirname "$0")
for a in "$@"; do printf '[%s]' "$a" >> "$d/calls"; done
printf '\n' >> "$d/calls"
printf '{"status":"idle","turn":1}\n'"#,
        );
        hc.pane_send_keys("t7", "esc enter").unwrap();
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        assert_eq!(calls.trim(), "[keys][--json][t7][esc][enter]");
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_send_text_is_refused() {
        let (dir, hc) = hc_script("echo bad > \"$(dirname \"$0\")/called\"\nexit 0");
        let err = hc.pane_send_text("t1", "draft").unwrap_err().to_string();
        assert_eq!(err, "hc cannot type text without Enter");
        assert!(!dir.path().join("called").exists());

        let rel = hc
            .release_agent("t1", "horch", "claude", 2)
            .unwrap_err()
            .to_string();
        assert_eq!(rel, "hc agents report their own status");
        hc.notification_show("title", "body").unwrap();
        assert_eq!(hc.integration_status(), None);
        assert!(!dir.path().join("called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_close_kills_then_removes() {
        let (dir, hc) = hc_script(
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/calls"
case "$1 $2 $3" in
"kill --json t1")
  printf '{"address":"t1","state":"finished"}\n';;
"kill --json t2")
  printf '{"error":{"hint":null,"kind":"finished","message":"already finished"}}\n' >&2
  exit 11;;
"kill --json t9")
  printf '{"error":{"hint":null,"kind":"not_found","message":"no terminal t9"}}\n' >&2
  exit 3;;
"rm t1 "*|"rm t1")
  printf 'removed t1\n';;
"rm t2 "*|"rm t2")
  printf 'removed t2\n';;
esac"#,
        );
        hc.pane_close("t1").unwrap();
        hc.pane_close("t2").unwrap();
        let missing = hc.pane_close("t9").unwrap_err();
        assert_eq!(
            missing.downcast_ref::<HcFailed>().unwrap().kind,
            "not_found"
        );

        let calls: Vec<String> = std::fs::read_to_string(dir.path().join("calls"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            calls,
            [
                "kill --json t1",
                "rm t1",
                "kill --json t2",
                "rm t2",
                "kill --json t9",
            ]
        );
    }

    #[cfg(unix)]
    fn hc_and_app_scripts(hc_body: &str, app_body: &str) -> (tempfile::TempDir, HcApp) {
        let dir = tempfile::tempdir().unwrap();
        let hc = dir.path().join("hc");
        let app = dir.path().join("herdr-app");
        let sock = dir.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        let warm_guard = "if [ \"$1\" = warm ]; then\n  exit 0\nfi";
        let warm_hc = crate::test_support::write_warmed(
            &hc,
            &format!("#!/bin/sh\n{warm_guard}\n{hc_body}\n"),
            &["warm"],
        );
        assert!(warm_hc.status.success());
        let warm_app = crate::test_support::write_warmed(
            &app,
            &format!("#!/bin/sh\n{warm_guard}\n{app_body}\n"),
            &["warm"],
        );
        assert!(warm_app.status.success());
        (dir, hc_app(&hc, &app, &sock))
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_calls_app_pane_focus() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/hc_calls"
printf '{"address":"term-7","state":"live","labels":{"herdr.space":"ws-1","herdr.tab":"tb-7"},"status":null,"status_ms":null}\n'"#,
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/app_calls"
printf '{"ok":true}\n'"#,
        );
        hc.focus_pane("ws-1", "term-7").unwrap();
        let calls = std::fs::read_to_string(dir.path().join("app_calls")).unwrap();
        assert!(calls.contains("pane.focus"), "{calls}");
        assert!(calls.contains("term-7"), "{calls}");
        assert!(calls.contains(r#"do tab.select {"id":"tb-7"}"#), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_orders_get_tab_then_pane() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
printf 'hc %s\n' "$*" >> "$d/order"
printf '{"address":"term-7","state":"live","labels":{"herdr.space":"ws-1","herdr.tab":"tb-7"},"status":null,"status_ms":null}\n'"#,
            r#"d=$(dirname "$0")
printf 'app %s\n' "$*" >> "$d/order"
printf '{"ok":true}\n'"#,
        );
        hc.focus_pane("ws-1", "term-7").unwrap();
        let order = std::fs::read_to_string(dir.path().join("order")).unwrap();
        let lines: Vec<&str> = order.lines().collect();
        assert_eq!(
            lines,
            [
                "hc get --json term-7",
                r#"app do tab.select {"id":"tb-7"}"#,
                r#"app do pane.focus {"terminal":"term-7"}"#,
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_ignores_tab_focus_failure() {
        let (dir, hc) = hc_and_app_scripts(
            r#"printf '{"address":"term-7","state":"live","labels":{"herdr.space":"ws-1","herdr.tab":"tb-7"},"status":null,"status_ms":null}\n'"#,
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/app_calls"
case "$1 $2" in
"do tab.select")
  printf 'tab not found\n' >&2
  exit 1;;
"do pane.focus")
  printf '{"ok":true}\n';;
esac"#,
        );
        hc.focus_pane("ws-1", "term-7").unwrap();
        let calls = std::fs::read_to_string(dir.path().join("app_calls")).unwrap();
        assert!(calls.contains(r#"do tab.select {"id":"tb-7"}"#), "{calls}");
        assert!(calls.contains("pane.focus"), "{calls}");
        assert!(calls.contains("term-7"), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_error_names_workspace_and_pane() {
        let (_dir, hc) = hc_and_app_scripts(
            "exit 1",
            r#"printf 'not found\n' >&2
exit 1"#,
        );
        let err = hc.focus_pane("ws-9", "pane-99").unwrap_err().to_string();
        assert!(err.contains("ws-9"), "{err}");
        assert!(err.contains("pane-99"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_space_new_returns_the_root_terminal() {
        let (dir, hc) = hc_and_app_scripts(
            "exit 0",
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/app_calls"
case "$1 $2" in
"do space.new")
  printf '{"space":"sp11","tab":"tb11","terminal":"t1"}\n';;
"do tab.new")
  printf '{"space":"sp11","tab":"tb22","terminal":"t5"}\n';;
"do tab.select")
  printf '{"ok":true}\n';;
"do pane.focus")
  printf '{"ok":true}\n';;
status)
  printf '{"ok":true}\n';;
esac"#,
        );
        let ws = hc
            .workspace_create("fleet", Some("/work/alpha"), false)
            .unwrap();
        assert_eq!(ws.workspace_id, "sp11");
        assert_eq!(ws.root_pane_id, "t1");
        assert_eq!(ws.tab_id.as_deref(), Some("tb11"));

        let term = hc.tab_new("sp11", "workers 2", "/work/alpha").unwrap();
        assert_eq!(term, "t5");
        hc.tab_focus("tb22").unwrap();
        assert!(hc.pane_focus_walk("tb22", "t5").unwrap());

        let calls = std::fs::read_to_string(dir.path().join("app_calls")).unwrap();
        assert!(
            calls.contains(r#"do space.new {"focus":false,"folder":"/work/alpha","name":"fleet"}"#)
                || calls.contains(r#""name":"fleet""#),
            "{calls}"
        );
        assert!(calls.contains(r#""name":"workers 2""#), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_split_uses_the_app_pane_id() {
        let (dir, hc) = hc_and_app_scripts(
            "echo hc >> \"$(dirname \"$0\")/hc_called\"\nexit 1",
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/app_calls"
case "$1" in
ls)
  printf '{"spaces":[{"id":"sp1","name":"fleet","folder":"/w","active":true,"tabs":[{"id":"tb1","name":"1","active":true,"settled":false,"terminals":[{"terminal":"t1","pane":"p77","status":"idle","app":"claude-code","name":null,"sub_agents":[]}]}]}]}\n';;
do)
  printf '{"pane":"p78","terminal":"t2"}\n';;
esac"#,
        );
        let new_term = hc.pane_split("t1", Direction::Right).unwrap();
        assert_eq!(new_term, "t2");
        let calls = std::fs::read_to_string(dir.path().join("app_calls")).unwrap();
        assert!(
            calls.contains(r#""pane":"p77""#),
            "must resolve t1 -> p77: {calls}"
        );
        assert!(calls.contains(r#""direction":"right""#), "{calls}");
        assert!(!dir.path().join("hc_called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_window_closed_fails_fleet_start_with_a_clear_message() {
        let (_dir, hc) = hc_and_app_scripts(
            "exit 0",
            r#"printf 'herdr-app: no Herdr window\n' >&2
exit 2"#,
        );
        let err = hc
            .workspace_create("fleet", Some("/work/alpha"), false)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "the Herdr app window is not open; open Herdr and run this again"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_geometry_calls_are_refused() {
        let (_dir, hc) = hc_script("exit 0");
        let host = crate::workspace::PaneHost::hc_app(hc);
        assert!(!host.caps().geometry);
        for res in [
            host.pane_layout(Some("t1")).map(|_| ()),
            host.pane_resize("t1", "right", 0.5).map(|_| ()),
            host.pane_move("t1", "tb1", Direction::Right, None, None)
                .map(|_| ()),
            host.pane_move_new_tab("t1", "workers 2").map(|_| ()),
        ] {
            let err = res.unwrap_err();
            let unsup = err
                .downcast_ref::<Unsupported>()
                .expect("Unsupported error");
            assert_eq!(unsup.backend, Backend::Hc);
        }
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_split_falls_back_to_a_labelled_run() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/hc_calls"
case "$1" in
get)
  printf '{"address":"t1","cwd":"/work/alpha","keep":true,"parent":null,"state":"live","labels":{"herdr.space":"sp9","herdr.tab":"tb9"},"status":null,"status_ms":null}\n';;
run)
  printf '{"address":"t2","agent":"zsh","cwd":"/work/alpha","state":"live","turn":0}\n';;
esac"#,
            "exit 2",
        );
        let addr = hc.pane_split("t1", Direction::Down).unwrap();
        assert_eq!(addr, "t2");
        let calls = std::fs::read_to_string(dir.path().join("hc_calls")).unwrap();
        let run_line = calls.lines().last().unwrap();
        assert!(
            run_line.contains("run --bg --json --keep --no-parent"),
            "{calls}"
        );
        assert!(run_line.contains("--cwd /work/alpha"), "{calls}");
        assert!(run_line.contains("--label herdr.space=sp9"), "{calls}");
        assert!(run_line.contains("--label herdr.tab=tb9"), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_fallback_terminal_has_no_parent_and_is_kept() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
case "$1" in
get)
  if [ "$3" = t1 ]; then
    printf '{"address":"t1","cwd":"/w","keep":true,"parent":null,"state":"live","labels":{"herdr.space":"sp1","herdr.tab":"tb1"},"status":null,"status_ms":null}\n'
  else
    cat "$d/created.json"
  fi;;
run)
  keep=false
  parent='"t1"'
  for a in "$@"; do
    [ "$a" = "--keep" ] && keep=true
    [ "$a" = "--no-parent" ] && parent=null
  done
  printf '{"address":"t2","cwd":"/w","keep":%s,"parent":%s,"state":"live","labels":{"herdr.space":"sp1","herdr.tab":"tb1"},"status":null,"status_ms":null}\n' "$keep" "$parent" > "$d/created.json"
  printf '{"address":"t2","agent":"zsh","cwd":"/w","state":"live","turn":0}\n';;
esac"#,
            "exit 2",
        );
        let addr = hc.pane_split("t1", Direction::Right).unwrap();
        assert_eq!(addr, "t2");
        let created: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("created.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(created["keep"], true);
        assert!(created["parent"].is_null(), "{created}");
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_close_with_the_window_closed_kills_by_label() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/hc_calls"
case "$1" in
ls)
  printf '{"hidden_finished":0,"terminals":[{"address":"t1"},{"address":"t3"}]}\n';;
kill)
  printf '{"address":"%s","state":"finished"}\n' "$3";;
rm)
  printf 'removed %s\n' "$2";;
esac"#,
            "exit 2",
        );
        hc.workspace_close("sp4").unwrap();
        let calls: Vec<String> = std::fs::read_to_string(dir.path().join("hc_calls"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            calls,
            [
                "ls --json --label herdr.space=sp4",
                "kill --json t1",
                "rm t1",
                "kill --json t3",
                "rm t3",
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_list_with_the_window_closed_reads_labels() {
        let (_dir, hc) = hc_and_app_scripts(
            r#"case "$1" in
ls)
  printf '{"hidden_finished":0,"terminals":[{"address":"t1"},{"address":"t2"},{"address":"t3"}]}\n';;
get)
  case "$3" in
  t1) printf '{"address":"t1","state":"live","labels":{"herdr.space":"sp2","herdr.tab":"tb1"},"status":null,"status_ms":null}\n';;
  t2) printf '{"address":"t2","state":"live","labels":{"herdr.space":"sp1","herdr.tab":"tb1"},"status":null,"status_ms":null}\n';;
  t3) printf '{"address":"t3","state":"live","labels":{"herdr.space":"sp2","herdr.tab":"tb2"},"status":null,"status_ms":null}\n';;
  esac;;
esac"#,
            "exit 2",
        );
        let spaces = hc.workspace_list().unwrap();
        let ids: Vec<&str> = spaces.iter().map(|w| w.workspace_id.as_str()).collect();
        assert_eq!(ids, ["sp1", "sp2"]);
        assert!(spaces.iter().all(|w| w.label.is_none()));

        let tabs = hc.tab_list("sp2").unwrap();
        let tab_ids: Vec<&str> = tabs.iter().map(|t| t.tab_id.as_str()).collect();
        assert_eq!(tab_ids, ["tb1", "tb2"]);
    }

    #[cfg(unix)]
    #[test]
    fn hcb_06_hc_children_never_inherit_sender_identity() {
        let env_log = tempfile::NamedTempFile::new().unwrap();
        let (_dir, hc) = hc_and_app_scripts(
            &format!(
                "printf 'id=%s scope=%s\\n' \"${{HC_TERMINAL_ID:-}}\" \"${{HC_SCOPE:-}}\" > '{}'\n\
                 printf '{{\"started\":true,\"status\":\"idle\",\"turn\":1}}\\n'\n",
                env_log.path().display()
            ),
            "exit 1",
        );
        hc.agent_prompt("t19", "hello").unwrap();
        assert_eq!(
            std::fs::read_to_string(env_log.path()).unwrap().trim(),
            "id= scope="
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_spaces_come_from_the_app_with_their_active_tab() {
        let (dir, hc) = hc_and_app_scripts(
            r#"echo hc >> "$(dirname "$0")/hc_called""#,
            r#"printf '{"spaces":[{"id":"sp1","name":"fleet","tabs":[{"id":"tb1"},{"id":"tb2","active":true}]},{"id":"sp2"}]}\n'"#,
        );
        let spaces: Vec<_> = hc
            .workspace_list()
            .unwrap()
            .into_iter()
            .map(|s| (s.workspace_id, s.label, s.active_tab_id))
            .collect();
        assert_eq!(
            spaces,
            [
                ("sp1".into(), Some("fleet".into()), Some("tb2".into())),
                ("sp2".into(), None, None),
            ]
        );
        assert!(!dir.path().join("hc_called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_tabs_come_from_the_app_numbered_from_1() {
        let (_dir, hc) = hc_and_app_scripts(
            "exit 1",
            r#"printf '{"spaces":[{"id":"sp1","tabs":[{"id":"tb1"}]},{"id":"sp2","tabs":[{"id":"tb7","name":"main","terminals":[{"terminal":"t1","pane":"p1"},{"terminal":"t2","pane":"p2"}]},{"id":"tb3"}]}]}\n'"#,
        );
        let tabs: Vec<_> = hc
            .tab_list("sp2")
            .unwrap()
            .into_iter()
            .map(|t| (t.number, t.tab_id, t.workspace_id, t.label, t.pane_count))
            .collect();
        assert_eq!(
            tabs,
            [
                (1, "tb7".into(), "sp2".into(), Some("main".into()), Some(2)),
                (2, "tb3".into(), "sp2".into(), None, Some(0)),
            ]
        );
        assert_eq!(
            hc.tab_list("sp9").unwrap_err().to_string(),
            "space sp9 not found in herdr-app ls"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_close_through_the_app_removes_only_finished_terminals() {
        let (dir, hc) = hc_and_app_scripts(
            r#"printf '%s\n' "$*" >> "$(dirname "$0")/calls"
if [ "$1" = ls ]; then
  printf '{"terminals":[{"address":"t1","state":"finished"},{"address":"t2","state":"live"},{"address":"t3","state":"finished"}]}\n'
else
  exit 3
fi"#,
            r#"printf 'app %s\n' "$*" >> "$(dirname "$0")/calls""#,
        );
        hc.workspace_close("sp4").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("calls")).unwrap(),
            "app do space.close {\"confirmed\":true,\"id\":\"sp4\"}\n\
             ls --all --json --label herdr.space=sp4\nrm t1\nrm t3\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_a_missing_herdr_app_is_an_error_and_not_a_closed_window() {
        let (dir, hc) = hc_script(r#"echo hc >> "$(dirname "$0")/hc_called""#);
        std::fs::remove_file(dir.path().join("herdr-app")).unwrap();
        for err in [
            hc.workspace_list().unwrap_err(),
            hc.tab_list("sp1").unwrap_err(),
            hc.workspace_close("sp1").unwrap_err(),
            hc.pane_split("t1", Direction::Right).unwrap_err(),
            hc.pane_focus_walk("tb1", "t1").unwrap_err(),
        ] {
            assert_eq!(
                err.to_string(),
                "herdr-app CLI not found on PATH; open the Herdr app"
            );
        }
        assert!(!dir.path().join("hc_called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_an_unreadable_app_reply_is_an_error_and_not_a_closed_window() {
        let (dir, hc) =
            hc_and_app_scripts(r#"echo hc >> "$(dirname "$0")/hc_called""#, "echo ' nope '");
        for err in [
            hc.workspace_list().unwrap_err(),
            hc.tab_list("sp1").unwrap_err(),
            hc.pane_split("t1", Direction::Right).unwrap_err(),
        ] {
            assert_eq!(err.to_string(), "could not parse herdr-app response: nope");
        }
        assert!(!dir.path().join("hc_called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_split_of_a_terminal_with_no_app_pane_falls_back_without_empty_values() {
        let (dir, hc) = hc_and_app_scripts(
            r#"if [ "$1" = get ]; then
  printf '{"address":"t1","cwd":"","state":"live","labels":{"herdr.space":"","herdr.tab":"tb9"}}\n'
else
  printf '%s\n' "$*" > "$(dirname "$0")/run"
  printf '{"address":"t2"}\n'
fi"#,
            r#"printf '{"spaces":[]}\n'"#,
        );
        assert_eq!(hc.pane_split("t1", Direction::Down).unwrap(), "t2");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("run")).unwrap(),
            "run --bg --json --keep --no-parent --label herdr.tab=tb9\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_split_of_a_finished_terminal_is_refused() {
        let (_dir, hc) = hc_and_app_scripts(
            r#"printf '{"address":"t1","state":"finished"}\n'"#,
            "exit 2",
        );
        assert_eq!(
            hc.pane_split("t1", Direction::Down)
                .unwrap_err()
                .to_string(),
            "hc get --json t1 failed (finished): terminal t1 has finished"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_new_tab_with_the_window_closed_runs_with_the_space_label() {
        let (dir, hc) = hc_and_app_scripts(
            r#"printf '%s\n' "$*" > "$(dirname "$0")/run"
printf '{"address":"t2"}\n'"#,
            "exit 2",
        );
        assert_eq!(hc.tab_new("sp1", "workers 1", "/w").unwrap(), "t2");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("run")).unwrap(),
            "run --bg --json --keep --no-parent --cwd /w --label herdr.space=sp1\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_07_a_refusal_of_an_open_window_is_the_error() {
        let (dir, hc) = hc_and_app_scripts(
            r#"echo hc >> "$(dirname "$0")/hc_called""#,
            r#"[ "$1" = status ] && exit 0
echo ' no room ' >&2
exit 2"#,
        );
        assert_eq!(
            hc.workspace_create("fleet", None, true)
                .unwrap_err()
                .to_string(),
            r#"hc herdr-app do space.new {"focus":true,"name":"fleet"} failed (herdr_app): no room"#
        );
        assert_eq!(
            hc.tab_new("sp1", "workers 1", "/w")
                .unwrap_err()
                .to_string(),
            r#"hc herdr-app do tab.new {"focus":false,"folder":"/w","name":"workers 1","space":"sp1"} failed (herdr_app): no room"#
        );
        assert_eq!(
            hc.agent_focus("t1").unwrap_err().to_string(),
            r#"hc herdr-app do pane.focus {"terminal":"t1"} failed (herdr_app): no room"#
        );
        assert_eq!(
            hc.tab_focus("tb1").unwrap_err().to_string(),
            r#"hc herdr-app do tab.select {"id":"tb1"} failed (herdr_app): no room"#
        );
        assert!(!hc.pane_focus_walk("tb1", "t1").unwrap());
        assert!(!dir.path().join("hc_called").exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_tabs_from_labels_follow_the_terminal_numbers() {
        let (_dir, hc) = hc_and_app_scripts(
            r#"case "$1 $3" in
ls*) printf '{"terminals":[{"address":"t10"},{"address":"t2"},{"address":"t3"},{"address":"t1"},{"address":"t4"}]}\n';;
"get t10") printf '{"address":"t10","state":"live","labels":{"herdr.tab":"tbA"}}\n';;
"get t2") printf '{"address":"t2","state":"live","labels":{"herdr.tab":"tbB"}}\n';;
"get t3") printf '{"address":"t3","state":"live","labels":{"herdr.tab":"tbB"}}\n';;
"get t1") printf '{"address":"t1","state":"live","labels":{"herdr.tab":""}}\n';;
"get t4") printf '{"address":"t4","state":"live"}\n';;
esac"#,
            "exit 2",
        );
        let tabs: Vec<_> = hc
            .tab_list("sp2")
            .unwrap()
            .into_iter()
            .map(|t| (t.number, t.tab_id, t.workspace_id, t.label, t.pane_count))
            .collect();
        assert_eq!(
            tabs,
            [
                (1, "tbB".into(), "sp2".into(), None, Some(2)),
                (2, "tbA".into(), "sp2".into(), None, Some(1)),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_spaces_from_labels_skip_ended_and_unlabelled_terminals() {
        let (dir, hc) = hc_and_app_scripts(
            r#"d=$(dirname "$0")
case "$1 $3" in
"ls ") printf '{"terminals":[{"address":"t1"},{"address":"t2"},{"address":"t3"},{"address":"t4"},{"address":"t5"}]}\n';;
"get t1") printf '{"address":"t1","state":"finished","labels":{"herdr.space":"sp1"}}\n';;
"get t2") echo '{"error":{"kind":"not_found"}}' >&2; exit 3;;
"get t3") printf '{"address":"t3","state":"live","labels":{"herdr.space":""}}\n';;
"get t4") printf '{"address":"t4","state":"live"}\n';;
"get t5") [ -e "$d/broken" ] && { echo ' boom ' >&2; exit 1; }
  printf '{"address":"t5","state":"live","labels":{"herdr.space":"sp5"}}\n';;
*) exit 7;;
esac"#,
            "exit 2",
        );
        let spaces: Vec<_> = hc
            .workspace_list()
            .unwrap()
            .into_iter()
            .map(|s| (s.workspace_id, s.label, s.active_tab_id))
            .collect();
        assert_eq!(spaces, [("sp5".into(), None, None)]);

        std::fs::write(dir.path().join("broken"), "").unwrap();
        assert_eq!(
            hc.workspace_list().unwrap_err().to_string(),
            "hc get --json t5 failed (unknown): boom"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_08_close_by_label_passes_a_gone_terminal_and_stops_at_a_failure() {
        let (dir, hc) = hc_and_app_scripts(
            r#"printf '%s\n' "$*" >> "$(dirname "$0")/calls"
case "$1 $3" in
ls*) printf '{"terminals":[{"address":"t1"},{"address":"t2"},{"address":"t3"}]}\n';;
"kill t1") echo '{"error":{"kind":"not_found","message":"no t1"}}' >&2; exit 3;;
"kill t2") echo '{"error":{"kind":"denied"}}' >&2; exit 4;;
esac"#,
            "exit 2",
        );
        assert_eq!(
            hc.workspace_close("sp4").unwrap_err().to_string(),
            r#"hc kill --json t2 failed (denied): {"error":{"kind":"denied"}}"#
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("calls")).unwrap(),
            "ls --json --label herdr.space=sp4\nkill --json t1\nkill --json t2\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_wait_output_tells_a_match_from_a_timeout() {
        let (dir, hc) = hc_script(
            r#"printf '%s\n' "$*" >> "$(dirname "$0")/calls"
case "$3" in
t1) printf '{"reason":"output"}\n';;
t2) printf '{"reason":"timeout"}\n';;
t3) echo nope;;
*) echo '{"error":{"kind":"not_found","message":"no terminal"}}' >&2; exit 3;;
esac"#,
        );
        assert!(hc.wait_output("t1", "all ready", 1001).unwrap());
        assert!(!hc.wait_output("t2", "ready", 1000).unwrap());
        assert_eq!(
            hc.wait_output("t3", "ready", 0).unwrap_err().to_string(),
            "could not parse hc wait response: nope"
        );
        assert_eq!(
            hc.wait_output("t4", "ready", 1).unwrap_err().to_string(),
            "hc wait --json t4 --output ready --timeout 1 failed (not_found): no terminal"
        );
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        assert_eq!(
            calls.lines().take(3).collect::<Vec<_>>(),
            [
                "wait --json t1 --output all ready --timeout 2",
                "wait --json t2 --output ready --timeout 1",
                "wait --json t3 --output ready --timeout 0",
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_read_knows_visible_and_recent_text() {
        let (_dir, hc) = hc_script("printf ' %s \\n' \"$*\"");
        assert_eq!(hc.pane_read("t1", "visible").unwrap(), " read t1 \n");
        for source in ["recent", "recent-unwrapped"] {
            assert_eq!(
                hc.pane_read("t1", source).unwrap(),
                " read t1 --lines 200 \n"
            );
        }
        assert_eq!(
            hc.pane_read("t1", "all").unwrap_err().to_string(),
            "unknown pane read source 'all'"
        );
        assert_eq!(
            hc.pane_get("t1").unwrap_err().to_string(),
            "could not parse hc response: get --json t1"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_a_missing_hc_names_the_way_to_get_it() {
        let (dir, hc) = hc_script("exit 0");
        std::fs::remove_file(dir.path().join("hc")).unwrap();
        for err in [
            hc.pane_read("t1", "visible").unwrap_err(),
            hc.wait_output("t1", "ready", 1).unwrap_err(),
        ] {
            assert_eq!(
                err.to_string(),
                "hc CLI not found on PATH; open the Herdr app or install herdr-core"
            );
        }
        assert!(!hc.server_reachable());
        assert!(hc.window_open());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_05_each_call_is_bounded_by_its_timeout_or_deadline() {
        let (_dir, hc) = hc_and_app_scripts("exec sleep 20", "exec sleep 20");
        let bound = Duration::from_millis(100);
        let timed = hc.clone().with_timeout(bound);
        for err in [
            timed.pane_read("t1", "visible").unwrap_err(),
            timed.tab_focus("tb1").unwrap_err(),
            timed.pane_focus_walk("tb1", "t1").unwrap_err(),
        ] {
            assert_eq!(err.to_string(), "herdr did not answer within 100 ms");
        }
        for call in [
            |hc: &HcApp| hc.pane_read("t1", "visible").map(|_| ()),
            |hc: &HcApp| hc.tab_focus("tb1"),
        ] {
            let due = hc.clone().until(Some(Instant::now() + bound));
            assert_eq!(
                call(&due).unwrap_err().to_string(),
                "herdr did not answer inside the push budget"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn hcb_15_worker_marks_and_sizes_are_read_from_hc() {
        let (dir, hc) = hc_and_app_scripts(
            r#"printf '%s\n' "$*" >> "$(dirname "$0")/calls"
case "$1 $3" in
ls*) printf '{"terminals":[{"address":"t2"},{"address":"t1"}]}\n';;
"get t1") printf '{"cols":120,"rows":40}\n';;
esac"#,
            r#"printf '{"spaces":[{"id":"sp1","tabs":[{"id":"tb1","active":true}]},{"id":"sp2","active":true,"tabs":[{"id":"tb2"},{"id":"tb3","active":true}]}]}\n'"#,
        );
        hc.mark_worker("t1").unwrap();
        assert_eq!(hc.marked_workers("sp1").unwrap(), ["t2", "t1"]);
        assert_eq!(hc.live_terminals("sp1").unwrap(), ["t2", "t1"]);
        assert_eq!(hc.cells("t1"), Some((120, 40)));
        assert_eq!(hc.cells("t2"), None);
        assert_eq!(hc.shown_tab().as_deref(), Some("tb3"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("calls")).unwrap(),
            "label t1 horch.worker=1\n\
             ls --json --label herdr.space=sp1 --label horch.worker=1\n\
             ls --json --label herdr.space=sp1\nget --json t1\nget --json t2\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hcb_16_the_core_answers_1_line_for_each_document_call() {
        use std::io::{BufRead, BufReader, Write};

        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let replies = [
            r#"{"result":{"version":7,"value":{"a":1}},"error":{"message":"ignored"}}"#,
            r#"{"result":null,"error":null}"#,
            r#"{"error":{"message":"boom"}}"#,
            "nope",
            r#"{"result":{}}"#,
            r#"{"error":{"message":"old","data":{"kind":"conflict"}}}"#,
            r#"{"error":{"message":"no","data":{"kind":"denied"}}}"#,
        ];
        let core = std::thread::spawn(move || {
            replies.map(|reply| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut request)
                    .unwrap();
                stream.write_all(format!("{reply}\n").as_bytes()).unwrap();
                request
            })
        });
        let hc = hc_app(Path::new("hc"), Path::new("herdr-app"), &sock);

        let document = hc.layout_document().unwrap();
        assert_eq!(document.version, 7);
        assert_eq!(document.value, serde_json::json!({"a": 1}));
        for message in [
            "hc doc.get failed (unknown): an empty reply",
            "hc doc.get failed (): boom",
            "could not parse the doc.get reply of herdr-core",
        ] {
            assert_eq!(hc.layout_document().unwrap_err().to_string(), message);
        }
        assert_eq!(hc.set_layout_document(&document).unwrap(), Saved::Written);
        assert_eq!(hc.set_layout_document(&document).unwrap(), Saved::Conflict);
        assert_eq!(
            hc.set_layout_document(&document).unwrap_err().to_string(),
            "hc doc.set failed (denied): no"
        );

        let requests = core.join().unwrap();
        assert_eq!(
            requests[0],
            "{\"id\":1,\"jsonrpc\":\"2.0\",\"method\":\"doc.get\",\"params\":{\"name\":\"herdr-app\"}}\n"
        );
        assert_eq!(
            requests[4],
            "{\"id\":1,\"jsonrpc\":\"2.0\",\"method\":\"doc.set\",\"params\":{\"name\":\"herdr-app\",\"value\":{\"a\":1},\"version\":7}}\n"
        );
    }
}
